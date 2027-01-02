//! Rust, yt/mod.rs, YouTube Music istemcisi — music.youtube.com'un kendi adresleriyle konuşur, hesap ve anahtar gerekmez.
//! Şarkılar, SoundCloud parçalarıyla aynı listelerde durabilen birer Track olur: akışının protokolü "youtube"dur,
//! sc.rs bu parçaları buraya yollar. Yanıtların okunması parse.rs'te, sesin indirilmesi stream.rs'te.

mod parse;
mod stream;

pub use parse::{All, Chip, Item, Page, Shelf};
pub use stream::{length_of, File};

use crate::sc::{Entry, EntryKind, Format, Media, Publisher, Res, Track, Transcoding, User};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

const ORIGIN: &str = "https://music.youtube.com";
pub const PROTOCOL: &str = "youtube";
/// Müzik değil, video yüklemesi
const CLIP: &str = "VIDEO";
/// Çerez onayı sayfası yerine içerik gelsin
const CONSENT: &str = "SOCS=CAI";
/// Bir listeden en çok bu kadar sayfa (100'er şarkı)
const PAGES_MAX: usize = 30;

// ---------------------------------------------------------------- kimlikler

/// YouTube'un kimlikleri yazıdır; listelerimizde sayı gerekir. Bu bit yanan sayılar YouTube'undur: SoundCloud
/// numaraları buraya ulaşmaz, sayı da telefondaki sayfanın (JavaScript) tam tutabildiği sınırın altında kalır.
const BIT: u32 = 52;

pub fn is_yt(id: u64) -> bool {
    id >> BIT == 1
}

/// Kanalın ya da videonun listelerimizdeki sayısı
pub fn key(name: &str) -> u64 {
    let h = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    });
    let mask = (1u64 << BIT) - 1;
    ((h ^ (h >> BIT)) & mask) | (1 << BIT)
}

/// Sayıdan videoya: görülen her şarkı bellekte, çalınanlar diskte de (istatistik yalnızca sayıyı saklar)
#[derive(Default)]
struct Names {
    seen: HashMap<u64, String>,
    saved: HashSet<u64>,
}

fn names() -> MutexGuard<'static, Names> {
    static NAMES: OnceLock<Mutex<Names>> = OnceLock::new();
    let all = NAMES.get_or_init(|| {
        let text = names_file().and_then(|p| std::fs::read_to_string(p).ok());
        let mut n = Names::default();
        for v in text.iter().flat_map(|t| t.lines()).filter(|v| is_video(v)) {
            n.seen.insert(key(v), v.to_owned());
            n.saved.insert(key(v));
        }
        Mutex::new(n)
    });
    all.lock().unwrap_or_else(|e| e.into_inner())
}

fn names_file() -> Option<PathBuf> {
    crate::session::config_dir().map(|d| d.join("youtube.txt"))
}

fn is_video(v: &str) -> bool {
    v.len() == 11 && is_name(v)
}

fn is_name(v: &str) -> bool {
    !v.is_empty()
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Videonun sayısı; bundan sonra sayıdan video bulunabilir
pub fn learn(video: &str) -> Option<u64> {
    is_video(video).then(|| {
        let id = key(video);
        names().seen.entry(id).or_insert_with(|| video.to_owned());
        id
    })
}

pub fn video_of(id: u64) -> Option<String> {
    is_yt(id).then(|| names().seen.get(&id).cloned()).flatten()
}

/// Parçanın videosu: kendi adresinden, yoksa bilinenlerden
fn video_in(t: &Track) -> Option<String> {
    let own = t.media.as_ref().and_then(|m| m.transcodings.first());
    own.filter(|x| x.protocol() == PROTOCOL)
        .map(|x| x.url.clone())
        .filter(|v| is_video(v))
        .or_else(|| video_of(t.id))
}

/// Çalınan şarkı: uygulama kapanıp açılınca da sayısından bulunabilsin
pub fn keep(t: &Track) {
    if !is_yt(t.id) {
        return;
    }
    let Some(v) = video_in(t) else { return };
    learn(&v);
    if !names().saved.insert(t.id) {
        return;
    }
    let Some(p) = names_file() else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(p) {
        let _ = writeln!(f, "{v}");
    }
}

// ---------------------------------------------------------------- parça ve kart

/// Adı ve varsa sayfası
#[derive(Clone, Default, Debug, PartialEq)]
struct Link {
    name: String,
    id: Option<String>,
}

#[derive(Default)]
struct Song {
    video: String,
    title: String,
    artists: Vec<Link>,
    album: Option<String>,
    secs: Option<u64>,
    art: Option<String>,
    plays: Option<u64>,
    explicit: bool,
    clip: bool,
}

fn user_of(artists: &[Link]) -> Option<User> {
    let names: Vec<&str> = artists.iter().map(|a| a.name.as_str()).collect();
    let page = artists.iter().find_map(|a| a.id.as_deref());
    (!names.is_empty()).then(|| User {
        id: page.map(key),
        username: names.join(", "),
        permalink_url: page.map(|p| format!("{ORIGIN}/channel/{p}")),
        avatar_url: None,
    })
}

impl Song {
    fn track(self) -> Option<Track> {
        let id = learn(&self.video)?;
        let user = user_of(&self.artists);
        let lead = self.artists.first().filter(|_| !self.clip);
        Some(Track {
            id,
            // videoda başlık çoğu zaman "Sanatçı - Şarkı"dır, orada ad ayıklanır
            publisher_metadata: Some(Publisher {
                artist: lead.map(|a| a.name.clone()),
                explicit: Some(self.explicit),
                album: self.album,
            }),
            title: Some(self.title),
            user,
            artwork_url: self.art,
            duration: self.secs.map(|s| s * 1000),
            playback_count: self.plays,
            policy: self.clip.then(|| CLIP.to_owned()),
            permalink_url: Some(format!("{ORIGIN}/watch?v={}", self.video)),
            media: Some(Media {
                transcodings: vec![Transcoding {
                    url: self.video,
                    preset: Some("aac_128k".into()),
                    snipped: None,
                    duration: None,
                    format: Some(Format {
                        protocol: Some(PROTOCOL.into()),
                        mime_type: Some("audio/mp4".into()),
                    }),
                }],
            }),
            ..Track::default()
        })
    }
}

/// Şarkının adının yanındaki not
pub fn is_clip(t: &Track) -> bool {
    is_yt(t.id) && t.policy.as_deref() == Some(CLIP)
}

// ---------------------------------------------------------------- bağlantılar

/// YouTube Music'te açılabilen bir yer
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Song(String),
    Album(String),
    List(String),
    Artist(String),
    /// bir rafın "tümü" sayfası, ruh hali sayfası
    Shelf {
        id: String,
        params: String,
    },
    /// ne olduğunu yalnızca YouTube bilir: @ad, albümün liste kimliği
    Ask(String),
}

impl Place {
    /// Sayfanın türünden ve kimliğinden
    fn of(kind: &str, id: &str) -> Option<Self> {
        let own = id.to_owned();
        Some(match kind {
            "MUSIC_PAGE_TYPE_ALBUM" | "MUSIC_PAGE_TYPE_AUDIOBOOK" => Place::Album(own),
            "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => Place::Artist(own),
            "MUSIC_PAGE_TYPE_PLAYLIST" => Place::List(id.strip_prefix("VL").unwrap_or(id).to_owned()),
            _ => return None,
        })
    }

    pub fn url(&self) -> String {
        match self {
            Place::Song(v) => format!("{ORIGIN}/watch?v={v}"),
            Place::Album(id) => format!("{ORIGIN}/browse/{id}"),
            Place::List(id) => format!("{ORIGIN}/playlist?list={id}"),
            Place::Artist(id) => format!("{ORIGIN}/channel/{id}"),
            Place::Shelf { id, params } => format!("{ORIGIN}/browse/{id}?params={params}"),
            Place::Ask(url) => url.clone(),
        }
    }

    /// YouTube ya da YouTube Music bağlantısı
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().split('#').next()?;
        let rest = text
            .strip_prefix("https://")
            .or(text.strip_prefix("http://"))
            .unwrap_or(text);
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (host, path) = path.split_once('/')?;
        let host = host.to_ascii_lowercase();
        let param = |name: &str| {
            let mut all = query.split('&').filter_map(|p| p.split_once('='));
            all.find(|(k, v)| *k == name && !v.is_empty()).map(|(_, v)| v)
        };
        let mut parts = path.split('/');
        let (first, second) = (parts.next()?, parts.next().unwrap_or(""));
        let song = |v: &str| is_video(v).then(|| Place::Song(v.to_owned()));
        let list = || {
            let id = param("list").filter(|l| is_name(l))?;
            Some(match id.starts_with("OLAK5uy_") {
                true => Place::Ask(format!("{ORIGIN}/playlist?list={id}")),
                false => Place::List(id.strip_prefix("VL").unwrap_or(id).to_owned()),
            })
        };
        if host == "youtu.be" {
            return song(first);
        }
        if ![
            "youtube.com",
            "www.youtube.com",
            "m.youtube.com",
            "music.youtube.com",
        ]
        .contains(&host.as_str())
        {
            return None;
        }
        match first {
            "watch" => param("v").and_then(song).or_else(list),
            "playlist" => list(),
            "shorts" | "live" | "embed" => song(second),
            "channel" | "browse" if is_name(second) => Some(match second {
                id if id.starts_with("MPRE") => Place::Album(id.to_owned()),
                id if id.starts_with("UC") && param("params").is_none() => Place::Artist(id.to_owned()),
                id if id.starts_with("VL") => Place::List(id[2..].to_owned()),
                id => Place::Shelf {
                    id: id.to_owned(),
                    params: param("params").unwrap_or_default().to_owned(),
                },
            }),
            at if at.len() > 1 && at.starts_with('@') => Some(Place::Ask(format!("{ORIGIN}/{at}"))),
            _ => None,
        }
    }

    fn entry(&self, title: String, subtitle: String, art: Option<String>) -> Entry {
        let url = self.url();
        let id = match self {
            Place::Artist(c) => key(c),
            _ => key(&url),
        };
        Entry {
            kind: match self {
                Place::Artist(_) => EntryKind::User(id),
                _ => EntryKind::Link(id),
            },
            title,
            subtitle,
            art_url: art.map(|a| sized(&a, 300)),
            url: Some(url),
        }
    }
}

/// Bizim açtığımız bir YouTube Music adresi mi
pub fn is_url(url: &str) -> bool {
    url.starts_with(ORIGIN)
}

// ---------------------------------------------------------------- kapaklar

pub fn is_art(url: &str) -> bool {
    url.contains(".googleusercontent.com/") || url.contains(".ggpht.com/") || is_still(url)
}

/// Videonun karesi: geniştir, ortası alınır
pub fn is_still(url: &str) -> bool {
    url.contains("ytimg.com/vi")
}

/// Resmin istenen boydaki adresi
pub fn sized(url: &str, px: u32) -> String {
    sized_to(url, px, px)
}

pub fn sized_to(url: &str, w: u32, h: u32) -> String {
    if is_still(url) {
        // …/vi/<video>/<ad>.jpg?…; küçük olanda siyah kenar yoktur ve her videoda bulunur
        let Some((head, tail)) = url.split_once("/vi/").or(url.split_once("/vi_webp/")) else {
            return url.to_owned();
        };
        let host = head.rsplit_once("//").map_or(head, |(_, h)| h);
        let video = tail.split('/').next().unwrap_or_default();
        let name = if h > 200 { "hq720" } else { "mqdefault" };
        return format!("https://{host}/vi/{video}/{name}.jpg");
    }
    match url.rsplit_once('=') {
        Some((base, tail)) if tail.starts_with(['w', 's', 'h']) && !tail.contains('/') => {
            format!("{base}=w{w}-h{h}-p-l90-rj")
        }
        _ => url.to_owned(),
    }
}

/// Track::art_url'un SoundCloud boy adları ("t300x300")
pub fn art(url: &str, size: &str) -> String {
    let px = size.trim_start_matches('t').split('x').next();
    // küçük kapaklar yüksek çözünürlüklü ekranda da net dursun
    let px = px.and_then(|n| n.parse::<u32>().ok()).unwrap_or(300).max(120);
    sized(url, px)
}

/// hq720 her videoda yok: yerine her zaman bulunan
pub fn smaller_still(url: &str) -> Option<String> {
    (is_still(url) && url.ends_with("/hq720.jpg")).then(|| url.replace("/hq720.jpg", "/mqdefault.jpg"))
}

// ---------------------------------------------------------------- istemci

/// Aramada tür
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Lists,
}

impl Kind {
    /// Sitedeki süzgeç düğmelerinin yolladığı değer
    fn params(self) -> &'static str {
        match self {
            Kind::All | Kind::Songs => "EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Kind::Videos => "EgWKAQIQAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Kind::Albums => "EgWKAQIYAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Kind::Artists => "EgWKAQIgAWoQEAMQBBAJEAoQBRAREBAQFQ%3D%3D",
            Kind::Lists => "EgeKAQQoAEABahIQAxAEEAkQDhAKEAUQERAQEBU%3D",
        }
    }
}

pub struct Yt {
    agent: ureq::Agent,
    visitor: Mutex<Option<String>>,
}

impl Yt {
    pub fn new(agent: ureq::Agent) -> Self {
        Self {
            agent,
            visitor: Mutex::new(None),
        }
    }

    /// `endpoint`e istek; `body`ye istemci bilgisi eklenir
    fn call(&self, endpoint: &str, body: Value) -> Res<Value> {
        let once = || self.call_once(endpoint, body.clone());
        match once() {
            // arada bir geri çevrilen istek hemen sonra kabul edilir
            Err(Failed { again: true, .. }) => once().map_err(|e| e.text),
            other => other.map_err(|e| e.text),
        }
    }

    fn call_once(&self, endpoint: &str, mut body: Value) -> Result<Value, Failed> {
        let (hl, gl) = place_and_tongue();
        let version = client_version();
        let visitor = self.visitor.lock().unwrap().clone().unwrap_or_default();
        body["context"] = json!({
            "client": {"clientName": "WEB_REMIX", "clientVersion": version, "hl": hl, "gl": gl, "visitorData": visitor},
            "user": {"lockedSafetyMode": false},
        });
        let mut req = self
            .agent
            .post(&format!("{ORIGIN}/youtubei/v1/{endpoint}"))
            .query("prettyPrint", "false")
            .set("Origin", ORIGIN)
            .set("Referer", &format!("{ORIGIN}/"))
            .set("Cookie", CONSENT)
            .set("X-YouTube-Client-Name", "67")
            .set("X-YouTube-Client-Version", &version);
        if !visitor.is_empty() {
            req = req.set("X-Goog-Visitor-Id", &visitor);
        }
        let v: Value = req
            .send_json(body)
            .map_err(Failed::from)?
            .into_json()
            .map_err(|e| Failed::plain(e.to_string()))?;
        if let Some(id) = v["responseContext"]["visitorData"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            self.visitor.lock().unwrap().get_or_insert_with(|| id.to_owned());
        }
        Ok(v)
    }

    fn browse(&self, id: &str, params: &str) -> Res<Value> {
        let mut body = json!({ "browseId": id });
        if !params.is_empty() {
            body["params"] = json!(params);
        }
        self.call("browse", body)
    }

    // ---------- sayfalar

    /// Ana sayfa; `params`: seçili ruh hali düğmesi
    pub fn home(&self, params: &str) -> Res<Page> {
        let mut page = parse::page(&self.browse("FEmusic_home", params)?);
        // ilk yanıtta üç dört raf gelir
        for _ in 0..2 {
            let Some(next) = page.next.take() else { break };
            let Ok(more) = self.more(&next) else { break };
            page.shelves.extend(more.shelves);
            page.next = more.next;
        }
        Ok(page)
    }

    /// Sayfanın devamı
    pub fn more(&self, token: &str) -> Res<Page> {
        Ok(parse::page(
            &self.call("browse", json!({ "continuation": token }))?,
        ))
    }

    /// Keşfet: listeler, yeni albümler, ruh halleri
    pub fn explore(&self) -> Res<Page> {
        let (charts, albums, moods) = std::thread::scope(|s| {
            let charts = s.spawn(|| self.browse("FEmusic_charts", ""));
            let albums = s.spawn(|| self.browse("FEmusic_new_releases_albums", ""));
            let moods = self.browse("FEmusic_moods_and_genres", "");
            (joined(charts.join()), joined(albums.join()), moods)
        });
        if let (Err(e), Err(_), Err(_)) = (&charts, &albums, &moods) {
            return Err(e.clone());
        }
        let mut page = Page::default();
        if let Ok(v) = &charts {
            page.shelves.extend(parse::page(v).shelves);
        }
        if let Ok(v) = &albums {
            let items = parse::grid(v);
            if !items.is_empty() {
                let title = t!("Yeni çıkan albümler", "New albums").to_owned();
                page.shelves.insert(
                    0,
                    Shelf {
                        title,
                        over: String::new(),
                        items,
                        rows: false,
                        all: None,
                    },
                );
            }
        }
        if let Ok(v) = &moods {
            page.chips = parse::moods(v);
        }
        Ok(page)
    }

    /// Bir rafın tümü ya da ruh hali sayfası
    pub fn shelf(&self, id: &str, params: &str) -> Res<Page> {
        let v = self.browse(id, params)?;
        let mut page = parse::page(&v);
        if page.shelves.is_empty() {
            let items = parse::grid(&v);
            if !items.is_empty() {
                page.shelves.push(Shelf {
                    title: String::new(),
                    over: String::new(),
                    items,
                    rows: false,
                    all: None,
                });
            }
        }
        Ok(page)
    }

    pub fn artist(&self, channel: &str) -> Res<Page> {
        let page = parse::artist(&self.browse(channel, "")?);
        page.ok_or_else(|| t!("Bu sanatçının sayfası yok", "This artist has no page").to_owned())
    }

    // ---------- arama

    pub fn search(&self, q: &str, kind: Kind) -> Res<Page> {
        if kind != Kind::All {
            let v = self.call("search", json!({ "query": q, "params": kind.params() }))?;
            return Ok(parse::results(&v));
        }
        // her türün ilk sonuçları tek sayfada
        let kinds = [
            Kind::Songs,
            Kind::Artists,
            Kind::Videos,
            Kind::Albums,
            Kind::Lists,
        ];
        let (found, top): (Vec<Res<Page>>, _) = std::thread::scope(|s| {
            let jobs: Vec<_> = kinds.iter().map(|k| s.spawn(|| self.search(q, *k))).collect();
            let top = self.call("search", json!({ "query": q })).ok();
            let found = jobs.into_iter().map(|j| joined(j.join())).collect();
            (found, top.as_ref().and_then(parse::top))
        });
        if let Some(Err(e)) = found.first().filter(|_| found.iter().all(Result::is_err)) {
            return Err(e.clone());
        }
        let mut page = Page {
            top,
            ..Page::default()
        };
        for (kind, one) in kinds.iter().zip(found) {
            let Ok(one) = one else { continue };
            let title = match kind {
                Kind::Videos => t!("Videolar", "Videos"),
                Kind::Albums => t!("Albümler", "Albums"),
                Kind::Artists => t!("Sanatçılar", "Artists"),
                Kind::Lists => t!("Çalma listeleri", "Playlists"),
                _ => t!("Şarkılar", "Songs"),
            };
            let items: Vec<Item> = one.shelves.into_iter().flat_map(|s| s.items).collect();
            if !items.is_empty() {
                page.shelves.push(Shelf {
                    title: title.to_owned(),
                    over: String::new(),
                    rows: matches!(kind, Kind::Songs),
                    items,
                    all: Some(All::Found(*kind)),
                });
            }
        }
        Ok(page)
    }

    /// Arama sonuçlarının devamı
    pub fn search_more(&self, token: &str) -> Res<Page> {
        Ok(parse::results(
            &self.call("search", json!({ "continuation": token }))?,
        ))
    }

    pub fn suggest(&self, q: &str) -> Res<Vec<String>> {
        let v = self.call("music/get_search_suggestions", json!({ "input": q }))?;
        Ok(parse::suggestions(&v))
    }

    // ---------- parçalar

    /// Bağlantıdaki parçalar → (başlık, parçalar)
    pub fn resolve(&self, url: &str) -> Res<(String, Vec<Track>)> {
        let unknown = || {
            t!(
                "Bu YouTube bağlantısı açılamadı",
                "Couldn't open this YouTube link"
            )
            .to_owned()
        };
        match Place::parse(url).ok_or_else(unknown)? {
            Place::Song(v) => {
                let t = self.songs(&[v])?.pop().ok_or_else(unknown)?;
                Ok((t.title().to_owned(), vec![t]))
            }
            Place::Album(id) => {
                let v = self.browse(&id, "")?;
                parse::album(&v).ok_or_else(unknown)
            }
            Place::List(id) => self.list(&id),
            Place::Artist(id) => {
                let page = self.artist(&id)?;
                let songs = page
                    .shelves
                    .into_iter()
                    .flat_map(|s| s.items)
                    .filter_map(Item::track);
                Ok((page.title, songs.collect()))
            }
            Place::Shelf { id, params } => {
                let page = self.shelf(&id, &params)?;
                let songs = page
                    .shelves
                    .into_iter()
                    .flat_map(|s| s.items)
                    .filter_map(Item::track);
                Ok((page.title, songs.collect()))
            }
            Place::Ask(url) => {
                let v = self.call("navigation/resolve_url", json!({ "url": url }))?;
                let id = v["endpoint"]["browseEndpoint"]["browseId"]
                    .as_str()
                    .ok_or_else(unknown)?;
                match Place::parse(&format!("{ORIGIN}/browse/{id}")) {
                    Some(Place::Ask(_)) | None => Err(unknown()),
                    Some(p) => self.resolve(&p.url()),
                }
            }
        }
    }

    fn list(&self, id: &str) -> Res<(String, Vec<Track>)> {
        let v = self.browse(&format!("VL{id}"), "")?;
        let missing = || t!("Bu liste yok ya da gizli", "This playlist is gone or private").to_owned();
        let (title, mut tracks, mut next) = parse::list(&v).ok_or_else(missing)?;
        // karışımlar bitmeden sürer
        let pages = if id.starts_with("RD") { 3 } else { PAGES_MAX };
        for _ in 1..pages {
            let Some(token) = next.take() else { break };
            let v = self.call("browse", json!({ "continuation": token }))?;
            let (more, after) = parse::list_more(&v);
            if more.is_empty() {
                break;
            }
            tracks.extend(more);
            next = after;
        }
        Ok((title, tracks))
    }

    /// Videolar, verilen sırada; artık olmayanlar atlanır
    pub fn songs(&self, videos: &[String]) -> Res<Vec<Track>> {
        let mut found: HashMap<u64, Track> = HashMap::new();
        for part in videos.chunks(40) {
            let v = match self.call("music/get_queue", json!({ "videoIds": part })) {
                Ok(v) => vec![v],
                // biri silinmişse hiçbirini söylemez: tek tek sorulur
                Err(e) if e.contains("HTTP 4") && part.len() > 1 => part
                    .iter()
                    .filter_map(|v| self.call("music/get_queue", json!({ "videoIds": [v] })).ok())
                    .collect(),
                Err(e) => return Err(e),
            };
            found.extend(v.iter().flat_map(parse::queue).map(|t| (t.id, t)));
        }
        Ok(videos.iter().filter_map(|v| found.remove(&key(v))).collect())
    }

    pub fn by_ids(&self, ids: &[u64]) -> Res<Vec<Track>> {
        let videos: Vec<String> = ids.iter().filter_map(|id| video_of(*id)).collect();
        if videos.is_empty() {
            return Ok(Vec::new());
        }
        self.songs(&videos)
    }

    /// Şarkının radyosu: benzerleri, kendisi hariç
    pub fn radio(&self, id: u64) -> Res<Vec<Track>> {
        let video = video_of(id).ok_or_else(|| t!("Bu şarkı tanınmıyor", "Unknown song").to_owned())?;
        let v = self.call(
            "next",
            json!({
                "videoId": video,
                "playlistId": format!("RDAMVM{video}"),
                "params": "wAEB",
                "isAudioOnly": true,
                "enablePersistentPlaylistPanel": true,
                "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
            }),
        )?;
        let mut seen = HashSet::from([id]);
        Ok(parse::queue(&v)
            .into_iter()
            .filter(|t| seen.insert(t.id))
            .collect())
    }
}

fn joined<T>(r: std::thread::Result<Res<T>>) -> Res<T> {
    r.unwrap_or_else(|_| Err("YouTube".into()))
}

/// İsteğin başarısızlığı
struct Failed {
    text: String,
    again: bool,
}

impl Failed {
    fn plain(text: String) -> Self {
        Self { text, again: false }
    }
}

impl From<ureq::Error> for Failed {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::Status(code, r) => {
                let v: Value = r.into_json().unwrap_or_default();
                let said = v["error"]["message"].as_str().unwrap_or_default();
                Self {
                    text: format!("YouTube Music: HTTP {code} {said}").trim_end().to_owned(),
                    again: matches!(code, 403 | 429 | 500..=599),
                }
            }
            e => Self::plain(tf!(
                "YouTube Music'e ulaşılamadı: {}",
                "Couldn't reach YouTube Music: {}",
                e
            )),
        }
    }
}

/// Sitenin sürüm adı tarihlidir
fn client_version() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let (y, m, d) = crate::util::civil(now.map_or(0, |n| n.as_secs() as i64 / 86_400));
    format!("1.{y:04}{m:02}{d:02}.01.00")
}

/// Rafların dili arayüzünki, ülkesi bilgisayarınki
fn place_and_tongue() -> (&'static str, String) {
    let hl = if crate::i18n::en() { "en" } else { "tr" };
    let home = sys_locale::get_locale().and_then(|l| country(&l));
    let gl = home.unwrap_or_else(|| if crate::i18n::en() { "US" } else { "TR" }.to_owned());
    (hl, gl)
}

/// "tr-TR", "tr_TR.UTF-8" → "TR"
fn country(locale: &str) -> Option<String> {
    let l = locale.split(['.', '@']).next()?;
    let parts = l.split(['-', '_']).skip(1);
    parts
        .filter(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_alphabetic()))
        .last()
        .map(str::to_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_stay_apart_and_fit_in_a_double() {
        let id = learn("dQw4w9WgXcQ").unwrap();
        assert!(is_yt(id) && !crate::files::is_file(id));
        assert_eq!(id as f64 as u64, id);
        assert_eq!(video_of(id).as_deref(), Some("dQw4w9WgXcQ"));
        assert!(!is_yt(2_147_483_647) && !is_yt(u64::MAX) && !is_yt(0));
        assert!(learn("kısa").is_none() && learn("").is_none());
    }

    #[test]
    fn links_open_the_right_place() {
        let p = |s: &str| Place::parse(s);
        let v = || Some(Place::Song("dQw4w9WgXcQ".into()));
        assert_eq!(
            p("https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVM"),
            v()
        );
        assert_eq!(p("https://youtu.be/dQw4w9WgXcQ?si=abc"), v());
        assert_eq!(p("www.youtube.com/shorts/dQw4w9WgXcQ"), v());
        assert_eq!(
            p("https://www.youtube.com/playlist?list=PLabc-1"),
            Some(Place::List("PLabc-1".into()))
        );
        assert_eq!(
            p("https://music.youtube.com/browse/MPREb_x1"),
            Some(Place::Album("MPREb_x1".into()))
        );
        assert_eq!(
            p("https://music.youtube.com/channel/UCabc"),
            Some(Place::Artist("UCabc".into()))
        );
        assert!(matches!(
            p("https://music.youtube.com/playlist?list=OLAK5uy_x"),
            Some(Place::Ask(_))
        ));
        assert!(matches!(p("https://www.youtube.com/@ad"), Some(Place::Ask(_))));
        for bad in [
            "https://soundcloud.com/a/b",
            "lofi",
            "https://youtube.com/",
            "https://youtu.be/kısa",
        ] {
            assert_eq!(p(bad), None, "{bad}");
        }
        // kendi yazdığımız adresler geri okunur
        for place in [
            Place::Album("MPREb_x1".into()),
            Place::List("PL1".into()),
            Place::Artist("UC1".into()),
            Place::Shelf {
                id: "MPADUC1".into(),
                params: "ggM%3D".into(),
            },
        ] {
            assert_eq!(p(&place.url()), Some(place));
        }
    }

    #[test]
    fn covers_come_in_the_size_asked_for() {
        let a = "https://lh3.googleusercontent.com/abc=w120-h120-l90-rj";
        assert_eq!(
            sized(a, 300),
            "https://lh3.googleusercontent.com/abc=w300-h300-p-l90-rj"
        );
        assert_eq!(
            art(a, "t67x67"),
            "https://lh3.googleusercontent.com/abc=w120-h120-p-l90-rj"
        );
        let v = "https://i.ytimg.com/vi/dQw4w9WgXcQ/sddefault.jpg?sqp=x&rs=y";
        assert_eq!(sized(v, 120), "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg");
        let big = sized(v, 500);
        assert_eq!(big, "https://i.ytimg.com/vi/dQw4w9WgXcQ/hq720.jpg");
        assert_eq!(smaller_still(&big).as_deref(), Some(sized(v, 120).as_str()));
        assert!(smaller_still(a).is_none() && is_art(a) && is_art(v));
        assert!(!is_art("https://i1.sndcdn.com/artworks-x-large.jpg"));
    }

    #[test]
    fn country_of_a_locale() {
        assert_eq!(country("tr-TR").as_deref(), Some("TR"));
        assert_eq!(country("en_US.UTF-8").as_deref(), Some("US"));
        assert_eq!(country("zh-Hant-TW").as_deref(), Some("TW"));
        assert_eq!(country("tr"), None);
        assert_eq!(country("C"), None);
    }
}
