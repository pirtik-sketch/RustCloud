//! Rust, sc.rs, SoundCloud api-v2 istemcisi (web player'ın API'si) — ureq + std thread, tokio yok

use crate::files;
use crate::util::{
    downsample_max, find_client_id, fmt_count, join_url, master_variant, parse_media_playlist, script_urls,
    stream_score, strip_query_param, MediaPlaylist,
};
use crate::yt::{self, Yt};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

pub type Res<T> = Result<T, String>;

const WEB_URL: &str = "https://soundcloud.com/";
const API_URL: &str = "https://api-v2.soundcloud.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const MAX_BODY: u64 = 64 * 1024 * 1024;
const HLS_WORKERS: usize = 4;
pub const PAGE: u32 = 40;

fn es(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// HTTP hata yanıtını okunur mesaja çevirir; bot korumasını (DataDome) ayrıca belirtir.
fn status_error(method: &str, url: &str, code: u16, resp: ureq::Response) -> String {
    let short = url.split('?').next().unwrap_or(url);
    let dd_header = resp.header("x-datadome").is_some() || resp.header("x-dd-b").is_some();
    let body = resp.into_string().unwrap_or_default();
    let blocked = dd_header || body.contains("captcha-delivery") || body.contains("datadome");
    let snippet: String = body.chars().filter(|c| !c.is_control()).take(160).collect();
    if blocked {
        tf!(
            "HTTP {} ({} {}) — SoundCloud bot koruması (DataDome) isteği engelledi",
            "HTTP {} ({} {}) — blocked by SoundCloud bot protection (DataDome)",
            code,
            method,
            short
        )
    } else if snippet.trim().is_empty() {
        format!("HTTP {code} ({method} {short})")
    } else {
        format!("HTTP {code} ({method} {short}): {snippet}")
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct User {
    pub id: Option<u64>,
    #[serde(default)]
    pub username: String,
    pub permalink_url: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Format {
    pub protocol: Option<String>,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Transcoding {
    pub url: String,
    pub preset: Option<String>,
    pub snipped: Option<bool>,
    pub duration: Option<u64>,
    pub format: Option<Format>,
}

impl Transcoding {
    pub fn protocol(&self) -> &str {
        self.format
            .as_ref()
            .and_then(|f| f.protocol.as_deref())
            .unwrap_or("")
    }
    fn mime(&self) -> &str {
        self.format
            .as_ref()
            .and_then(|f| f.mime_type.as_deref())
            .unwrap_or("")
    }
    fn score(&self) -> Option<i32> {
        stream_score(
            self.protocol(),
            self.mime(),
            self.preset.as_deref().unwrap_or(""),
            self.snipped == Some(true),
        )
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Media {
    #[serde(default)]
    pub transcodings: Vec<Transcoding>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Track {
    pub id: u64,
    pub title: Option<String>,
    pub user: Option<User>,
    pub artwork_url: Option<String>,
    pub waveform_url: Option<String>,
    pub duration: Option<u64>,
    pub full_duration: Option<u64>,
    pub playback_count: Option<u64>,
    pub genre: Option<String>,
    pub policy: Option<String>,
    pub track_authorization: Option<String>,
    pub media: Option<Media>,
    pub permalink_url: Option<String>,
    pub created_at: Option<String>,
    pub likes_count: Option<u64>,
    pub reposts_count: Option<u64>,
    pub comment_count: Option<u64>,
    /// akışta: parçayı yeniden paylaşan kişi (kendi gönderisiyse None)
    #[serde(default)]
    pub reposted_by: Option<String>,
    /// akışta: gönderinin zamanı
    #[serde(default)]
    pub posted_at: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// yayıncı bilgisi: asıl sanatçı adı (Last.fm için)
    #[serde(default)]
    pub publisher_metadata: Option<Publisher>,
    /// sanatçı dosyayı indirmeye açmış mı
    #[serde(default)]
    pub downloadable: Option<bool>,
    #[serde(default)]
    pub has_downloads_left: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Publisher {
    #[serde(default)]
    pub artist: Option<String>,
    /// müstehcen söz işareti (E)
    #[serde(default)]
    pub explicit: Option<bool>,
    #[serde(default, rename = "album_title")]
    pub album: Option<String>,
}

/// Parça yorumu; `timestamp` parçanın kaçıncı milisaniyesine yazıldığı
#[derive(Debug, Clone, Deserialize)]
pub struct Comment {
    pub id: u64,
    #[serde(default)]
    pub body: String,
    pub timestamp: Option<u64>,
    pub created_at: Option<String>,
    pub user: Option<User>,
}

impl Track {
    /// Last.fm için (sanatçı, parça adı)
    pub fn scrobble_names(&self) -> (String, String) {
        let title = self.title().trim();
        if let Some(a) = self
            .publisher_metadata
            .as_ref()
            .and_then(|p| p.artist.as_deref())
            .map(str::trim)
        {
            if !a.is_empty() {
                // "Sanatçı - Parça" başlığında sanatçı tekrarını at
                let t = title
                    .strip_prefix(a)
                    .and_then(|r| r.trim_start().strip_prefix(['-', '–', '—']))
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                    .unwrap_or(title);
                return (a.to_owned(), t.to_owned());
            }
        }
        crate::util::split_artist_title(title, self.artist())
    }

    pub fn transcoding_badge(&self) -> String {
        self.pick_transcoding()
            .map(|t| match t.preset.as_deref().unwrap_or("") {
                // dosyada etiketi okurken yazılır: "FLAC 44,1 kHz"
                p if self.is_file() => p.to_owned(),
                p => crate::util::format_badge(p, t.protocol()),
            })
            .unwrap_or_default()
    }

    /// Bilgisayardaki bir dosya mı (files.rs)
    pub fn is_file(&self) -> bool {
        files::is_file(self.id)
    }

    /// YouTube Music'ten mi (yt/mod.rs)
    pub fn is_yt(&self) -> bool {
        yt::is_yt(self.id)
    }

    /// SoundCloud'un kendi parçası mı: yorumu, yeniden paylaşımı, sayfası orada
    pub fn is_sc(&self) -> bool {
        !self.is_file() && !self.is_yt()
    }

    pub fn title(&self) -> &str {
        self.title.as_deref().unwrap_or("")
    }

    pub fn artist_id(&self) -> Option<u64> {
        self.user.as_ref().and_then(|u| u.id)
    }

    pub fn artist_url(&self) -> Option<String> {
        self.user.as_ref().and_then(|u| u.permalink_url.clone())
    }

    pub fn artist(&self) -> &str {
        self.user.as_ref().map(|u| u.username.as_str()).unwrap_or("")
    }

    /// Playlist yanıtlarında ilk birkaç parçadan sonrası sadece id ile gelir.
    pub fn is_stub(&self) -> bool {
        self.title.is_none()
    }

    fn transcodings(&self) -> &[Transcoding] {
        self.media
            .as_ref()
            .map(|m| m.transcodings.as_slice())
            .unwrap_or(&[])
    }

    /// Go+ parçaları: sadece ~30 sn önizleme çalınabilir.
    pub fn is_preview(&self) -> bool {
        // yalnızca şifreli yayınlanan parçanın açık bir önizlemesi de yoktur; "30 sn" bilgisi onu anlatmaz
        if self.is_drm_only() {
            return false;
        }
        let t = self.transcodings();
        self.policy.as_deref() == Some("SNIP") || (!t.is_empty() && t.iter().all(|x| x.snipped == Some(true)))
    }

    pub fn duration_ms(&self) -> u64 {
        if self.is_preview() {
            return self
                .transcodings()
                .iter()
                .find_map(|t| t.duration)
                .unwrap_or(30_000);
        }
        // Go+ parçasında `duration` üye olmayana açılan kısa süredir, gerçek uzunluk `full_duration`
        let known = if self.is_drm_only() {
            self.full_duration.or(self.duration)
        } else {
            self.duration.or(self.full_duration)
        };
        known.unwrap_or(0)
    }

    /// size: "t67x67", "t300x300" … (sndcdn boyut son ekleri)
    pub fn art_url(&self, size: &str) -> Option<String> {
        let base = self
            .artwork_url
            .as_deref()
            .or_else(|| self.user.as_ref().and_then(|u| u.avatar_url.as_deref()))?;
        if base.starts_with(files::ART) {
            return Some(base.to_owned());
        }
        if yt::is_art(base) {
            return Some(yt::art(base, size));
        }
        Some(base.replacen("-large.", &format!("-{size}."), 1))
    }

    pub fn waveform_json_url(&self) -> Option<String> {
        let u = self.waveform_url.as_deref()?;
        Some(match u.strip_suffix(".png") {
            Some(stem) => format!("{stem}.json"),
            None => u.to_owned(),
        })
    }

    pub fn pick_transcoding(&self) -> Option<&Transcoding> {
        self.transcodings()
            .iter()
            .filter_map(|t| t.score().map(|s| (s, t)))
            .max_by_key(|(s, _)| *s)
            .map(|(_, t)| t)
    }

    pub fn is_playable(&self) -> bool {
        self.pick_transcoding().is_some()
    }

    /// Yalnızca şifreli (cbc/ctr-encrypted-hls) stream'i olan parça.
    pub fn is_drm_only(&self) -> bool {
        let t = self.transcodings();
        !t.is_empty() && t.iter().all(|x| x.protocol().contains("encrypted"))
    }

    /// Uygulamada çalınamayan ya da kısa çalınan parçanın adının yanındaki not
    pub fn note(&self) -> Option<&'static str> {
        if self.is_drm_only() {
            Some(t!("yalnızca SoundCloud'da", "only on SoundCloud"))
        } else if !self.is_playable() {
            Some(t!("çalınamaz", "not playable"))
        } else if self.is_preview() {
            Some(t!("önizleme", "preview"))
        } else if yt::is_clip(self) {
            Some("video")
        } else {
            None
        }
    }

    pub fn album(&self) -> &str {
        let p = self.publisher_metadata.as_ref();
        p.and_then(|p| p.album.as_deref()).unwrap_or("")
    }

    pub fn is_explicit(&self) -> bool {
        self.publisher_metadata
            .as_ref()
            .is_some_and(|p| p.explicit == Some(true))
    }

    /// Sanatçı bu parçayı SoundCloud'da indirmeye açmış
    pub fn is_downloadable(&self) -> bool {
        self.downloadable == Some(true) && self.has_downloads_left != Some(false)
    }

    pub fn transcoding_summary(&self) -> String {
        self.transcodings()
            .iter()
            .map(|t| format!("{}/{}", t.protocol(), t.mime()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Parçanın sesinin geldiği yer
pub enum Stream {
    Progressive(String),
    Hls { base: String, list: MediaPlaylist },
    Tube(Box<yt::File>),
}

fn not_ts(bytes: Vec<u8>) -> Res<Vec<u8>> {
    if bytes.first() == Some(&0x47) {
        return Err("MPEG-TS segmentleri desteklenmiyor".into());
    }
    Ok(bytes)
}

fn comments_of(page: Page) -> (Vec<Comment>, Option<String>) {
    let list = page
        .collection
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Comment>(v).ok())
        .filter(|c| !c.body.trim().is_empty())
        .collect();
    (list, page.next_href)
}

fn tracks_from(values: Vec<Value>) -> Vec<Track> {
    values
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect()
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    collection: Vec<Value>,
    next_href: Option<String>,
}

/// Giriş yapan kullanıcı (/me)
#[derive(Debug, Clone, Deserialize)]
pub struct Me {
    pub id: u64,
    #[serde(default)]
    pub username: String,
    pub avatar_url: Option<String>,
    pub followers_count: Option<u64>,
    pub followings_count: Option<u64>,
    pub permalink_url: Option<String>,
}

/// Sanatçı profili (başlık bandı ve sağ sütun için)
#[derive(Debug, Clone, Default)]
pub struct Profile {
    pub username: String,
    pub full_name: String,
    pub city: String,
    pub description: String,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    pub verified: bool,
    pub followers: u64,
    pub followings: u64,
    pub tracks: u64,
    pub likes: u64,
    pub permalink_url: Option<String>,
    /// (başlık, adres) — profildeki bağlantılar
    pub links: Vec<(String, String)>,
    pub spotlight: Vec<Track>,
    /// son beğendikleri (sağ sütunda birkaçı gösterilir)
    pub recent_likes: Vec<Track>,
}

/// Profil sekmeleri
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProfileTab {
    All,
    Popular,
    Tracks,
    Albums,
    Playlists,
    Likes,
    Reposts,
}

impl ProfileTab {
    pub fn is_tracks(self) -> bool {
        !matches!(self, ProfileTab::Albums | ProfileTab::Playlists)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EntryKind {
    Playlist(u64),
    User(u64),
    /// SoundCloud'un hazırladığı liste (karışımlar, listeler): kimliği yok, bağlantısından açılır
    Link(u64),
}

/// Playlist ya da kişi satırı
#[derive(Debug, Clone)]
pub struct Entry {
    pub kind: EntryKind,
    pub title: String,
    pub subtitle: String,
    pub art_url: Option<String>,
    /// soundcloud.com sayfası (tarayıcıda açmak için)
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Library {
    Feed,
    Likes,
    Playlists,
    Followings,
    Followers,
}

impl Library {
    fn is_tracks(self) -> bool {
        matches!(self, Library::Feed | Library::Likes)
    }
}

pub enum LibPage {
    Tracks(Vec<Track>, Option<String>),
    Entries(Vec<Entry>, Option<String>),
}

/// Koleksiyon öğesinden parça: ya doğrudan track ya da {track: {...}} sarmalı (beğeni/akış).
fn track_of(mut v: Value) -> Option<Track> {
    if v.get("kind").and_then(Value::as_str) == Some("track") {
        return serde_json::from_value(v).ok();
    }
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("").to_owned();
    let by = v
        .get("user")
        .and_then(|u| u.get("username"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let at = v.get("created_at").and_then(Value::as_str).map(str::to_owned);
    let inner = v.get_mut("track")?.take();
    if !inner.is_object() {
        return None;
    }
    let mut t: Track = serde_json::from_value(inner).ok()?;
    if kind.contains("repost") {
        t.reposted_by = by;
    }
    t.posted_at = at.or_else(|| t.created_at.clone());
    Some(t)
}

/// Koleksiyon öğesinden playlist/kişi: doğrudan ya da {playlist: {...}} sarmalı (kitaplık).
fn entry_of(mut v: Value) -> Option<Entry> {
    if let Some(inner) = v.get_mut("playlist").map(Value::take) {
        if inner.is_object() {
            return entry_of(inner);
        }
    }
    let kind = v.get("kind")?.as_str()?.to_owned();
    let id = || v.get("id").and_then(Value::as_u64);
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    let user_s = |k: &str| {
        v.get("user")
            .and_then(|u| u.get(k))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let small = |u: String| u.replacen("-large.", "-t67x67.", 1);
    match kind.as_str() {
        "user" => Some(Entry {
            kind: EntryKind::User(id()?),
            title: s("username").unwrap_or_default(),
            subtitle: tf!(
                "{} takipçi · {} parça",
                "{} followers · {} tracks",
                fmt_count(n("followers_count")),
                n("track_count")
            ),
            art_url: s("avatar_url").map(small),
            url: s("permalink_url"),
        }),
        "playlist" => Some(Entry {
            kind: EntryKind::Playlist(id()?),
            title: s("title").unwrap_or_default(),
            subtitle: tf!(
                "{} · {} parça",
                "{} · {} tracks",
                user_s("username").unwrap_or_default(),
                n("track_count")
            ),
            art_url: s("artwork_url").or_else(|| user_s("avatar_url")).map(small),
            url: s("permalink_url"),
        }),
        // sayısal kimliği yoktur; bağlantısıyla açılır
        "system-playlist" => {
            let url = s("permalink_url")?;
            let key = url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |a, b| {
                (a ^ b as u64).wrapping_mul(0x0100_0000_01b3)
            });
            Some(Entry {
                kind: EntryKind::Link(key),
                title: s("short_title").or_else(|| s("title")).unwrap_or_default(),
                subtitle: s("short_description")
                    .or_else(|| s("description"))
                    .unwrap_or_default(),
                art_url: s("calculated_artwork_url")
                    .or_else(|| s("artwork_url"))
                    .map(small),
                url: Some(url),
            })
        }
        _ => None,
    }
}

/// Keşfet rafı: başlık + listeler
#[derive(Debug, Clone)]
pub struct Shelf {
    pub title: String,
    pub entries: Vec<Entry>,
}

/// "mixed-selections" yanıtı → raflar; tanınmayan öğeler atlanır
fn shelves_of(collection: Vec<Value>) -> Vec<Shelf> {
    collection
        .into_iter()
        .filter_map(|mut v| {
            let title = v["title"].as_str()?.trim().to_owned();
            let items = match v["items"].take() {
                Value::Array(a) => a,
                Value::Object(mut o) => match o.remove("collection") {
                    Some(Value::Array(a)) => a,
                    _ => return None,
                },
                _ => return None,
            };
            let entries: Vec<Entry> = items
                .into_iter()
                .filter_map(entry_of)
                .filter(|e| !e.title.is_empty())
                .collect();
            (!entries.is_empty() && !title.is_empty()).then_some(Shelf { title, entries })
        })
        .collect()
}

/// Birden çok sanatçının parçalarını yeniden eskiye tek akışta birleştirir
fn merge_newest(lists: Vec<Vec<Track>>, max: usize) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<(i64, Track)> = lists
        .into_iter()
        .flatten()
        .filter(|t| seen.insert(t.id))
        .map(|mut t| {
            let at = t.created_at.as_deref().and_then(crate::util::iso_to_unix);
            t.posted_at = t.created_at.clone();
            (at.unwrap_or(0), t)
        })
        .collect();
    all.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    all.truncate(max);
    all.into_iter().map(|(_, t)| t).collect()
}

pub struct Sc {
    agent: ureq::Agent,
    client_id: Mutex<Option<String>>,
    token: Mutex<Option<String>>,
    pub yt: Yt,
}

impl Sc {
    pub fn new() -> Self {
        let agent = crate::net::builder().user_agent(USER_AGENT).build();
        Self {
            yt: Yt::new(agent.clone()),
            agent,
            client_id: Mutex::new(None),
            token: Mutex::new(None),
        }
    }

    pub fn set_token(&self, token: Option<String>) {
        *self.token.lock().unwrap() = token;
    }

    fn client_id(&self) -> Res<String> {
        if let Some(id) = self.client_id.lock().unwrap().clone() {
            return Ok(id);
        }
        let id = self.discover_client_id()?;
        *self.client_id.lock().unwrap() = Some(id.clone());
        Ok(id)
    }

    /// Web player'ın JS bundle'larından client_id okunur; kodda sabit anahtar yok.
    fn discover_client_id(&self) -> Res<String> {
        let html = self.get_text(WEB_URL)?;
        let scripts = script_urls(&html);
        if scripts.is_empty() {
            return Err("soundcloud.com script listesi bulunamadı".into());
        }
        // client_id genelde son bundle'larda olur
        for url in scripts.iter().rev() {
            if let Ok(js) = self.get_text(url) {
                if let Some(id) = find_client_id(&js) {
                    return Ok(id);
                }
            }
        }
        Err("client_id bulunamadı (web player değişmiş olabilir)".into())
    }

    fn get_text(&self, url: &str) -> Res<String> {
        self.agent.get(url).call().map_err(es)?.into_string().map_err(es)
    }

    /// SoundCloud dışındaki açık servisler (LRCLIB, ListenBrainz…) için JSON GET; 404 → None
    pub fn get_json(&self, url: &str, params: &[(&str, &str)]) -> Res<Option<Value>> {
        let mut req = self
            .agent
            .get(url)
            .set("User-Agent", crate::net::APP_AGENT)
            .set("Accept", "application/json");
        for (k, v) in params {
            req = req.query(k, v);
        }
        match req.call() {
            Ok(r) => r.into_json().map(Some).map_err(es),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(ureq::Error::Status(code, r)) => Err(status_error("GET", url, code, r)),
            Err(e) => Err(es(e)),
        }
    }

    /// SoundCloud dışındaki bir servise form gönder, JSON yanıtını al (çeviri)
    pub fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Res<Value> {
        match self.agent.post(url).send_form(form) {
            Ok(r) => r.into_json().map_err(es),
            Err(ureq::Error::Status(code, r)) => Err(status_error("POST", url, code, r)),
            Err(e) => Err(es(e)),
        }
    }

    /// Herkese açık bir sayfanın HTML'i (liste aktarma için)
    pub fn get_page(&self, url: &str) -> Res<String> {
        let resp = self
            .agent
            .get(url)
            .set("Accept-Language", "en-US,en;q=0.9")
            .call()
            .map_err(es)?;
        let mut buf = Vec::new();
        resp.into_reader()
            .take(MAX_BODY)
            .read_to_end(&mut buf)
            .map_err(es)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    pub fn get_bytes(&self, url: &str) -> Res<Vec<u8>> {
        // bilgisayardaki kapak
        if let Some(path) = url.strip_prefix(files::ART) {
            return std::fs::read(path).map_err(es);
        }
        let resp = match (self.agent.get(url).call(), yt::smaller_still(url)) {
            (Err(_), Some(smaller)) => self.agent.get(&smaller).call(),
            (r, _) => r,
        };
        let resp = resp.map_err(es)?;
        let mut buf = Vec::new();
        resp.into_reader()
            .take(MAX_BODY)
            .read_to_end(&mut buf)
            .map_err(es)?;
        Ok(buf)
    }

    fn get_bytes_retry(&self, url: &str) -> Res<Vec<u8>> {
        self.get_bytes(url).or_else(|_| self.get_bytes(url))
    }

    /// api-v2 GET; 401/403'te client_id bir kez yenilenip tekrar denenir.
    fn api<T: DeserializeOwned>(&self, url: &str, params: &[(&str, &str)]) -> Res<T> {
        for attempt in 0..2 {
            let cid = self.client_id()?;
            let mut req = self
                .agent
                .get(url)
                .set("Accept", "application/json")
                .set("Origin", "https://soundcloud.com")
                .set("Referer", WEB_URL);
            if let Some(token) = self.token.lock().unwrap().as_deref() {
                req = req.set("Authorization", &format!("OAuth {token}"));
            }
            for (k, v) in params {
                req = req.query(k, v);
            }
            req = req.query("client_id", &cid);
            match req.call() {
                Ok(resp) => return resp.into_json::<T>().map_err(es),
                Err(ureq::Error::Status(code, _)) if (code == 401 || code == 403) && attempt == 0 => {
                    *self.client_id.lock().unwrap() = None;
                }
                Err(ureq::Error::Status(code, resp)) => return Err(status_error("GET", url, code, resp)),
                Err(e) => return Err(es(e)),
            }
        }
        Err("client_id yenilendi ama istek yine reddedildi".into())
    }

    /// Teşhis: girişsiz ham istek; durum kodu, sunucu başlıkları ve gövdenin başı.
    pub fn diag_request(&self, method: &str, path: &str) -> String {
        let cid = match self.client_id() {
            Ok(c) => c,
            Err(e) => return format!("client_id yok: {e}"),
        };
        let req = self
            .agent
            .request(method, &format!("{API_URL}{path}"))
            .set("Accept", "application/json")
            .set("Origin", "https://soundcloud.com")
            .set("Referer", WEB_URL)
            .query("client_id", &cid);
        let resp = match req.send_string("") {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(e) => return format!("bağlantı hatası: {e}"),
        };
        let code = resp.status();
        let heads: Vec<String> = ["server", "x-datadome", "x-dd-b", "content-type", "set-cookie"]
            .iter()
            .filter_map(|h| {
                resp.header(h)
                    .map(|v| format!("{h}={}", v.chars().take(60).collect::<String>()))
            })
            .collect();
        let body = resp.into_string().unwrap_or_default();
        let snippet: String = body.chars().filter(|c| !c.is_control()).take(200).collect();
        format!("{code} [{}] {snippet}", heads.join("; "))
    }

    /// Beğenilen parça id'leri (kalplerin dolu/boş gösterimi için).
    pub fn liked_ids(&self) -> Res<std::collections::HashSet<u64>> {
        let mut out = std::collections::HashSet::new();
        let mut page: Page = self.api(&format!("{API_URL}/me/track_likes/ids"), &[("limit", "5000")])?;
        for _ in 0..20 {
            out.extend(page.collection.iter().filter_map(Value::as_u64));
            let Some(next) = page.next_href.take() else { break };
            page = self.api(&strip_query_param(&next, "client_id"), &[])?;
        }
        Ok(out)
    }

    /// Otomatik oynatma için benzer parçalar
    pub fn related(&self, track: u64) -> Res<Vec<Track>> {
        if yt::is_yt(track) {
            return self.yt.radio(track);
        }
        // bilgisayardaki dosyanın benzerleri, SoundCloud'daki karşılığınınkilerdir
        let track = match files::is_file(track) {
            true => files::twin(self, track)?.id,
            false => track,
        };
        let page: Page = self.api(&format!("{API_URL}/tracks/{track}/related"), &[("limit", "30")])?;
        Ok(tracks_from(page.collection))
    }

    /// Ham GET (güncelleme indirme gibi büyük dosyalar için; okuma çağırana kalır)
    pub fn get_raw(&self, url: &str) -> Res<ureq::Response> {
        self.agent.get(url).call().map_err(es)
    }

    /// GitHub'daki son sürüm: (etiket, sayfa adresi, bu platformun exe indirme adresi)
    pub fn latest_release(&self) -> Res<(String, String, Option<String>)> {
        let v: Value = self
            .agent
            .get("https://api.github.com/repos/pirtik-sketch/RustCloud/releases/latest")
            .set("Accept", "application/vnd.github+json")
            .call()
            .map_err(es)?
            .into_json()
            .map_err(es)?;
        let tag = v["tag_name"].as_str().ok_or("tag_name yok")?.to_owned();
        let url = v["html_url"]
            .as_str()
            .unwrap_or("https://github.com/pirtik-sketch/RustCloud/releases/latest")
            .to_owned();
        let asset = v["assets"].as_array().and_then(|a| {
            a.iter()
                .find(|x| x["name"].as_str() == Some(crate::updater::asset_name()))
                .and_then(|x| x["browser_download_url"].as_str())
                .map(str::to_owned)
        });
        Ok((tag, url, asset))
    }

    /// Takip edilen kullanıcı id'leri ("Takiptesin" gösterimi için).
    pub fn following_ids(&self, me: u64) -> Res<std::collections::HashSet<u64>> {
        let mut out = std::collections::HashSet::new();
        if let Ok(mut page) = self.api::<Page>(&format!("{API_URL}/me/followings/ids"), &[("limit", "5000")])
        {
            for _ in 0..20 {
                out.extend(page.collection.iter().filter_map(Value::as_u64));
                let Some(next) = page.next_href.take() else { break };
                page = self.api(&strip_query_param(&next, "client_id"), &[])?;
            }
            return Ok(out);
        }
        // yedek: takip listesini sayfa sayfa gez
        let mut page: Page = self.api(
            &format!("{API_URL}/users/{me}/followings"),
            &[("limit", "200"), ("linked_partitioning", "1")],
        )?;
        for _ in 0..25 {
            out.extend(
                page.collection
                    .iter()
                    .filter_map(|u| u.get("id").and_then(Value::as_u64)),
            );
            let Some(next) = page.next_href.take() else { break };
            page = self.api(&strip_query_param(&next, "client_id"), &[])?;
        }
        Ok(out)
    }

    /// Kişi ya da playlist araması (kind: "users" | "playlists_without_albums")
    pub fn search_entries(&self, kind: &str, q: &str) -> Res<Vec<Entry>> {
        let page: Page = self.api(&format!("{API_URL}/search/{kind}"), &[("q", q), ("limit", "40")])?;
        Ok(page.collection.into_iter().filter_map(entry_of).collect())
    }

    /// Arama kutusu için öneriler (SoundCloud'un kendi otomatik tamamlaması)
    pub fn suggest(&self, q: &str) -> Res<Vec<String>> {
        let v: Value = self.api(&format!("{API_URL}/search/queries"), &[("q", q), ("limit", "8")])?;
        Ok(v["collection"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x["output"].as_str().or(x["query"].as_str()))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default())
    }

    pub fn search(&self, q: &str, offset: u32) -> Res<Vec<Track>> {
        let (limit, offset) = (PAGE.to_string(), offset.to_string());
        let page: Page = self.api(
            &format!("{API_URL}/search/tracks"),
            &[
                ("q", q),
                ("limit", &limit),
                ("offset", &offset),
                ("linked_partitioning", "1"),
            ],
        )?;
        Ok(tracks_from(page.collection))
    }

    /// Parça, playlist/albüm veya profil linkini çözer → (başlık, parçalar).
    pub fn resolve(&self, input: &str) -> Res<(String, Vec<Track>)> {
        if yt::Place::parse(input).is_some() {
            return self.yt.resolve(input);
        }
        let mut url = input.trim().replace("://m.soundcloud.com", "://soundcloud.com");
        if url.contains("on.soundcloud.com") {
            // kısa link: yönlendirmeyi takip edip son adresi al
            url = self.agent.get(&url).call().map_err(es)?.get_url().to_owned();
        }
        let v: Value = self.api(&format!("{API_URL}/resolve"), &[("url", url.as_str())])?;
        let kind = v["kind"].as_str().unwrap_or_default().to_owned();
        match kind.as_str() {
            "track" => {
                let t: Track = serde_json::from_value(v).map_err(es)?;
                Ok((t.title().to_owned(), vec![t]))
            }
            "playlist" | "system-playlist" => self.playlist_from(&v),
            "user" => {
                let id = v["id"].as_u64().ok_or("kullanıcı id'si yok")?;
                let name = v["username"].as_str().unwrap_or("Profil").to_owned();
                let page: Page = self.api(&format!("{API_URL}/users/{id}/tracks"), &[("limit", "50")])?;
                Ok((
                    tf!("{} — parçalar", "{} — tracks", name),
                    tracks_from(page.collection),
                ))
            }
            other => Err(format!("bu link türü desteklenmiyor: {other}")),
        }
    }

    fn playlist_from(&self, v: &Value) -> Res<(String, Vec<Track>)> {
        let title = v["title"].as_str().unwrap_or("Playlist").to_owned();
        let raw = v["tracks"].as_array().cloned().unwrap_or_default();
        Ok((title, self.fill_stubs(tracks_from(raw))?))
    }

    pub fn me(&self) -> Res<Me> {
        self.api(&format!("{API_URL}/me"), &[])
    }

    fn page(&self, url: &str, first: bool) -> Res<Page> {
        if first {
            self.api(url, &[("limit", "50"), ("linked_partitioning", "1")])
        } else {
            // next_href zaten offset/limit taşır; eski client_id'yi çıkar, api() yenisini ekler
            self.api(&strip_query_param(url, "client_id"), &[])
        }
    }

    fn track_page(&self, url: &str, first: bool) -> Res<LibPage> {
        let p = self.page(url, first)?;
        Ok(LibPage::Tracks(
            p.collection.into_iter().filter_map(track_of).collect(),
            p.next_href,
        ))
    }

    fn entry_page(&self, url: &str, first: bool) -> Res<LibPage> {
        let p = self.page(url, first)?;
        Ok(LibPage::Entries(
            p.collection.into_iter().filter_map(entry_of).collect(),
            p.next_href,
        ))
    }

    /// İlk deneme hata verir ya da boş dönerse yedek uç noktayı dener.
    fn with_fallback(first: Res<LibPage>, fallback: impl FnOnce() -> Res<LibPage>) -> Res<LibPage> {
        let empty = match &first {
            Ok(LibPage::Tracks(v, None)) => v.is_empty(),
            Ok(LibPage::Entries(v, None)) => v.is_empty(),
            Ok(_) => false,
            Err(_) => true,
        };
        if empty {
            fallback().or(first)
        } else {
            first
        }
    }

    /// Keşfet rafları (hesap gerekmez; hesap varsa kişisel karışımlar da gelir)
    pub fn discover(&self) -> Res<Vec<Shelf>> {
        let page: Page = self.api(&format!("{API_URL}/mixed-selections"), &[("limit", "12")])?;
        Ok(shelves_of(page.collection))
    }

    /// Hesapsız akış: verilen sanatçıların son parçaları, yeniden eskiye
    pub fn feed_of(&self, artists: &[u64]) -> Res<Vec<Track>> {
        const PER_ARTIST: &str = "12";
        let next = AtomicUsize::new(0);
        let out: Mutex<Vec<Vec<Track>>> = Mutex::new(Vec::new());
        let err: Mutex<Option<String>> = Mutex::new(None);
        std::thread::scope(|s| {
            for _ in 0..HLS_WORKERS.min(artists.len()) {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(id) = artists.get(i) else { return };
                    let r =
                        self.api::<Page>(&format!("{API_URL}/users/{id}/tracks"), &[("limit", PER_ARTIST)]);
                    match r {
                        Ok(p) => out.lock().unwrap().push(tracks_from(p.collection)),
                        Err(e) => {
                            err.lock().unwrap().get_or_insert(e);
                        }
                    }
                });
            }
        });
        let lists = out.into_inner().unwrap();
        match err.into_inner().unwrap() {
            // birkaç sanatçı okunamadıysa kalanları göster; hepsi okunamadıysa hata
            Some(e) if lists.is_empty() => Err(e),
            _ => Ok(merge_newest(lists, 150)),
        }
    }

    /// Kitaplık bölümünün ilk sayfası (giriş gerekli).
    pub fn library(&self, lib: Library, me: u64) -> Res<LibPage> {
        let u = |path: String| format!("{API_URL}{path}");
        match lib {
            Library::Feed => self.track_page(&u("/stream".into()), true),
            Library::Likes => Self::with_fallback(
                self.track_page(&u(format!("/users/{me}/track_likes")), true),
                || self.track_page(&u(format!("/users/{me}/likes")), true),
            ),
            Library::Playlists => {
                Self::with_fallback(self.entry_page(&u("/me/library/all".into()), true), || {
                    self.entry_page(&u(format!("/users/{me}/playlists")), true)
                })
            }
            Library::Followings => self.entry_page(&u(format!("/users/{me}/followings")), true),
            Library::Followers => self.entry_page(&u(format!("/users/{me}/followers")), true),
        }
    }

    pub fn library_next(&self, lib: Library, next_href: &str) -> Res<LibPage> {
        if lib.is_tracks() {
            self.track_page(next_href, false)
        } else {
            self.entry_page(next_href, false)
        }
    }

    /// Playlist ya da kişi satırına tıklanınca parçaları.
    pub fn open_entry(&self, kind: EntryKind) -> Res<(Vec<Track>, Option<String>)> {
        match kind {
            EntryKind::Playlist(id) => {
                let v: Value = self.api(&format!("{API_URL}/playlists/{id}"), &[])?;
                Ok((self.playlist_from(&v)?.1, None))
            }
            EntryKind::User(id) => match self.track_page(&format!("{API_URL}/users/{id}/tracks"), true)? {
                LibPage::Tracks(t, next) => Ok((t, next)),
                LibPage::Entries(..) => Ok((Vec::new(), None)),
            },
            // bağlantısı olan listeler resolve ile açılır (çağıran halleder)
            EntryKind::Link(_) => Ok((Vec::new(), None)),
        }
    }

    /// Birinin beğendiği parçalar, en yenisi başta
    fn liked_tracks(&self, id: u64) -> Res<LibPage> {
        Self::with_fallback(
            self.track_page(&format!("{API_URL}/users/{id}/track_likes"), true),
            || self.track_page(&format!("{API_URL}/users/{id}/likes"), true),
        )
    }

    /// Profil bilgisi + bağlantılar, öne çıkanlar, son beğeniler (üçü isteğe bağlı: hata verirse boş kalır)
    pub fn profile(&self, id: u64) -> Res<Profile> {
        let v: Value = self.api(&format!("{API_URL}/users/{id}"), &[])?;
        let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_owned();
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        let banner = v["visuals"]["visuals"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|x| x["visual_url"].as_str())
            .map(str::to_owned);
        let mut city = s("city");
        let country = s("country_code");
        if !country.is_empty() {
            city = if city.is_empty() {
                country
            } else {
                format!("{city}, {country}")
            };
        }
        let links = self
            .api::<Value>(
                &format!("{API_URL}/users/soundcloud:users:{id}/web-profiles"),
                &[],
            )
            .ok()
            .and_then(|w| w.as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|l| {
                let url = l["url"].as_str()?.to_owned();
                if !url.starts_with("http") {
                    return None;
                }
                let title = l["title"]
                    .as_str()
                    .filter(|t| !t.trim().is_empty())
                    .or(l["username"].as_str())
                    .or(l["network"].as_str())
                    .unwrap_or(url.as_str())
                    .to_owned();
                Some((title, url))
            })
            .collect();
        let spotlight = match self.track_page(&format!("{API_URL}/users/{id}/spotlight"), true) {
            Ok(LibPage::Tracks(t, _)) => t,
            _ => Vec::new(),
        };
        let recent_likes = match self.liked_tracks(id) {
            Ok(LibPage::Tracks(t, _)) => t.into_iter().take(3).collect(),
            _ => Vec::new(),
        };
        Ok(Profile {
            username: s("username"),
            full_name: s("full_name"),
            city,
            description: s("description"),
            avatar_url: v["avatar_url"]
                .as_str()
                .map(|u| u.replacen("-large.", "-t500x500.", 1)),
            banner_url: banner,
            verified: v["verified"].as_bool().unwrap_or(false),
            followers: n("followers_count"),
            followings: n("followings_count"),
            tracks: n("track_count"),
            likes: n("likes_count"),
            permalink_url: v["permalink_url"].as_str().map(str::to_owned),
            links,
            spotlight,
            recent_likes,
        })
    }

    /// Parça yorumları (en yeniler önce); devamı için next_href
    pub fn comments(&self, track: u64) -> Res<(Vec<Comment>, Option<String>)> {
        if files::is_file(track) || yt::is_yt(track) {
            return Ok((Vec::new(), None));
        }
        let page: Page = self.api(
            &format!("{API_URL}/tracks/{track}/comments"),
            &[
                ("threaded", "0"),
                ("filter_replies", "0"),
                ("sort", "newest"),
                ("limit", "100"),
                ("offset", "0"),
                ("linked_partitioning", "1"),
            ],
        )?;
        Ok(comments_of(page))
    }

    /// Son 100 yorumun parçada yazıldığı saniyeler
    pub fn comment_times(&self, track: u64) -> Res<Vec<f64>> {
        if files::is_file(track) || yt::is_yt(track) {
            return Ok(Vec::new());
        }
        let page: Page = self.api(
            &format!("{API_URL}/tracks/{track}/comments"),
            &[
                ("threaded", "0"),
                ("filter_replies", "0"),
                ("sort", "newest"),
                ("limit", "100"),
                ("offset", "0"),
            ],
        )?;
        let list = comments_of(page).0;
        Ok(list
            .iter()
            .filter_map(|c| c.timestamp)
            .map(|ms| ms as f64 / 1000.0)
            .collect())
    }

    pub fn comments_next(&self, next_href: &str) -> Res<(Vec<Comment>, Option<String>)> {
        Ok(comments_of(self.page(next_href, false)?))
    }

    /// Profil sekmesinin ilk sayfası
    pub fn profile_tab(&self, id: u64, tab: ProfileTab) -> Res<LibPage> {
        let u = |path: &str| format!("{API_URL}{path}");
        match tab {
            ProfileTab::All | ProfileTab::Tracks => self.track_page(&u(&format!("/users/{id}/tracks")), true),
            ProfileTab::Popular => self.track_page(&u(&format!("/users/{id}/toptracks")), true),
            ProfileTab::Likes => self.liked_tracks(id),
            ProfileTab::Reposts => self.track_page(&u(&format!("/stream/users/{id}/reposts")), true),
            ProfileTab::Albums => self.entry_page(&u(&format!("/users/{id}/albums")), true),
            ProfileTab::Playlists => Self::with_fallback(
                self.entry_page(&u(&format!("/users/{id}/playlists_without_albums")), true),
                || self.entry_page(&u(&format!("/users/{id}/playlists")), true),
            ),
        }
    }

    /// next_href ile parça sayfası (kişi parçaları, akış, beğeniler).
    pub fn tracks_next(&self, next_href: &str) -> Res<(Vec<Track>, Option<String>)> {
        match self.track_page(next_href, false)? {
            LibPage::Tracks(t, next) => Ok((t, next)),
            LibPage::Entries(..) => Ok((Vec::new(), None)),
        }
    }

    fn fill_stubs(&self, mut tracks: Vec<Track>) -> Res<Vec<Track>> {
        let ids: Vec<u64> = tracks.iter().filter(|t| t.is_stub()).map(|t| t.id).collect();
        for chunk in ids.chunks(50) {
            let joined = chunk.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
            let full: Vec<Value> = self.api(&format!("{API_URL}/tracks"), &[("ids", &joined)])?;
            for f in tracks_from(full) {
                if let Some(slot) = tracks.iter_mut().find(|t| t.id == f.id) {
                    *slot = f;
                }
            }
        }
        tracks.retain(|t| !t.is_stub()); // erişilemeyen parçalar düşer
        Ok(tracks)
    }

    /// Birçok parça, verilen sırada; artık ulaşılamayanlar atlanır
    pub fn tracks_by_ids(&self, ids: &[u64]) -> Res<Vec<Track>> {
        // bilgisayardaki dosyalar SoundCloud'a sorulmaz; artık bilinmeyenler atlanır
        let find = |id: &u64| match files::is_file(*id) {
            true => files::known(*id),
            false => Some(Track {
                id: *id,
                ..Track::default()
            }),
        };
        let (tube, rest): (Vec<u64>, Vec<u64>) = ids.iter().partition(|id| yt::is_yt(**id));
        let list = self.fill_stubs(rest.iter().filter_map(find).collect());
        if tube.is_empty() {
            return list;
        }
        // biri yanıt vermezse ötekinin şarkıları yine gelsin
        let (mut list, other) = match (list, self.yt.by_ids(&tube)) {
            (Ok(a), b) => (a, b.unwrap_or_default()),
            (Err(_), Ok(b)) if !b.is_empty() => (Vec::new(), b),
            (Err(e), _) => return Err(e),
        };
        list.extend(other);
        let place: std::collections::HashMap<u64, usize> =
            ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        list.sort_by_key(|t| place.get(&t.id).copied());
        Ok(list)
    }

    pub fn track_by_id(&self, id: u64) -> Res<Track> {
        if yt::is_yt(id) {
            let gone = || {
                t!(
                    "Bu şarkı YouTube Music'te bulunamadı",
                    "This song isn't on YouTube Music"
                )
                .to_owned()
            };
            return self.yt.by_ids(&[id])?.pop().ok_or_else(gone);
        }
        self.api(&format!("{API_URL}/tracks/{id}"), &[])
    }

    /// Parçanın sesini belleğe indirir. Geçmişten gelen parçanın yetki anahtarı bayatsa
    /// parça bilgisi yenilenip bir kez daha denenir.
    pub fn fetch_audio(&self, t: &Track, progress: &AtomicU32, cancel: &AtomicBool) -> Res<Vec<u8>> {
        if t.is_yt() {
            return self.yt.download(t, progress, cancel);
        }
        let once = |t: &Track| {
            let all = match self.stream_of(t)? {
                Stream::Progressive(url) => self.download_progressive(&url, progress, cancel)?,
                Stream::Hls { base, list } => {
                    self.download_hls(&base, &list, 0..list.segments.len(), progress, cancel)?
                }
                Stream::Tube(_) => return self.yt.download(t, progress, cancel),
            };
            not_ts(all)
        };
        match once(t) {
            Err(e) if e.contains("HTTP 4") && !cancel.load(Relaxed) => once(&self.track_by_id(t.id)?),
            other => other,
        }
    }

    /// Parçanın akışını aç, sesini indirme (bkz. `piece`)
    pub fn open_stream(&self, t: &Track) -> Res<Stream> {
        if t.is_yt() {
            return self.yt.open(t).map(|f| Stream::Tube(Box::new(f)));
        }
        match self.stream_of(t) {
            Err(e) if e.contains("HTTP 4") => self.stream_of(&self.track_by_id(t.id)?),
            other => other,
        }
    }

    /// Parçanın `from`. saniyesinden `len` saniyelik bölümü → (ses, bölümün başladığı saniye).
    /// `dur`: parçanın süresi, sn
    pub fn piece(
        &self,
        stream: &Stream,
        dur: f64,
        from: f64,
        len: f64,
        cancel: &AtomicBool,
    ) -> Res<(Vec<u8>, f64)> {
        let progress = AtomicU32::new(0);
        let (data, start) = match stream {
            Stream::Hls { base, list } => {
                let (range, start) = list.cover(from, from + len);
                let data = self.download_hls(base, list, range, &progress, cancel)?;
                (data, start)
            }
            Stream::Progressive(url) => self.progressive_piece(url, dur, from, len, cancel)?,
            Stream::Tube(f) => self.yt.piece(f, from, len, cancel)?,
        };
        Ok((not_ts(data)?, start))
    }

    fn stream_of(&self, t: &Track) -> Res<Stream> {
        let tc = t.pick_transcoding().ok_or_else(|| {
            if t.is_drm_only() {
                t!(
                    "bu parça DRM korumalı, SoundCloud sadece şifreli stream veriyor",
                    "this track is DRM-protected; SoundCloud only serves encrypted streams"
                )
                .to_string()
            } else {
                tf!(
                    "desteklenen format yok [{}]",
                    "no supported format [{}]",
                    t.transcoding_summary()
                )
            }
        })?;

        #[derive(Deserialize)]
        struct StreamUrl {
            url: String,
        }
        let mut params: Vec<(&str, &str)> = Vec::new();
        if let Some(auth) = t.track_authorization.as_deref() {
            params.push(("track_authorization", auth));
        }
        let stream: StreamUrl = self.api(&tc.url, &params)?;
        if tc.protocol() == "progressive" {
            return Ok(Stream::Progressive(stream.url));
        }
        let mut base = stream.url;
        let mut text = self.get_text(&base)?;
        if let Some(variant) = master_variant(&text) {
            base = join_url(&base, &variant);
            text = self.get_text(&base)?;
        }
        let list = parse_media_playlist(&text)?;
        Ok(Stream::Hls { base, list })
    }

    /// Sabit hızlı mp3'ün bir bölümü: saniyeler bayt aralığına çevrilir
    fn progressive_piece(
        &self,
        url: &str,
        dur: f64,
        from: f64,
        len: f64,
        cancel: &AtomicBool,
    ) -> Res<(Vec<u8>, f64)> {
        let part = |a: u64, b: u64| {
            let range = format!("bytes={a}-{b}");
            self.agent.get(url).set("Range", &range).call().map_err(es)
        };
        // "bytes 0-1/4194304"
        let head = part(0, 1)?;
        let size = head
            .header("Content-Range")
            .and_then(|v| v.rsplit('/').next()?.parse::<u64>().ok())
            .filter(|_| head.status() == 206 && dur > 1.0);
        let Some(size) = size else {
            let all = self.download_progressive(url, &AtomicU32::new(0), cancel)?;
            return Ok((all, 0.0));
        };
        let byte = |t: f64| ((t / dur).clamp(0.0, 1.0) * size as f64) as u64;
        let (a, b) = (byte(from), byte(from + len).min(size.saturating_sub(1)));
        let mut data = Vec::new();
        let body = part(a, b.max(a))?.into_reader();
        body.take(MAX_BODY).read_to_end(&mut data).map_err(es)?;
        Ok((data, a as f64 / size as f64 * dur))
    }

    fn download_progressive(&self, url: &str, progress: &AtomicU32, cancel: &AtomicBool) -> Res<Vec<u8>> {
        let resp = self.agent.get(url).call().map_err(es)?;
        let total: Option<u64> = resp.header("Content-Length").and_then(|v| v.parse().ok());
        let mut reader = resp.into_reader().take(MAX_BODY);
        let mut buf = Vec::with_capacity(total.unwrap_or(0).min(MAX_BODY) as usize);
        let mut chunk = [0u8; 32 * 1024];
        loop {
            if cancel.load(Relaxed) {
                return Err("iptal".into());
            }
            let n = reader.read(&mut chunk).map_err(es)?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(total) = total {
                progress.store((buf.len() as u64 * 1000 / total.max(1)).min(1000) as u32, Relaxed);
            }
        }
        Ok(buf)
    }

    fn download_hls(
        &self,
        base: &str,
        pl: &MediaPlaylist,
        range: std::ops::Range<usize>,
        progress: &AtomicU32,
        cancel: &AtomicBool,
    ) -> Res<Vec<u8>> {
        let urls: Vec<String> = pl
            .init
            .iter()
            .chain(&pl.segments[range])
            .map(|s| join_url(base, s))
            .collect();

        let parts = self.fetch_parallel(&urls, progress, cancel)?;
        let mut out = Vec::with_capacity(parts.iter().map(Vec::len).sum());
        for part in parts {
            out.extend_from_slice(&part);
        }
        Ok(out)
    }

    /// Segmentleri sırayı koruyarak HLS_WORKERS thread ile indirir.
    fn fetch_parallel(
        &self,
        urls: &[String],
        progress: &AtomicU32,
        cancel: &AtomicBool,
    ) -> Res<Vec<Vec<u8>>> {
        let n = urls.len();
        let slots: Vec<Mutex<Option<Vec<u8>>>> = (0..n).map(|_| Mutex::new(None)).collect();
        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let first_err: Mutex<Option<String>> = Mutex::new(None);

        std::thread::scope(|s| {
            for _ in 0..HLS_WORKERS.min(n) {
                s.spawn(|| loop {
                    if cancel.load(Relaxed) || first_err.lock().unwrap().is_some() {
                        return;
                    }
                    let i = next.fetch_add(1, Relaxed);
                    if i >= n {
                        return;
                    }
                    match self.get_bytes_retry(&urls[i]) {
                        Ok(bytes) => {
                            *slots[i].lock().unwrap() = Some(bytes);
                            let d = done.fetch_add(1, Relaxed) + 1;
                            progress.store((d * 1000 / n) as u32, Relaxed);
                        }
                        Err(e) => {
                            first_err.lock().unwrap().get_or_insert(e);
                            return;
                        }
                    }
                });
            }
        });

        if cancel.load(Relaxed) {
            return Err("iptal".into());
        }
        if let Some(e) = first_err.into_inner().unwrap() {
            return Err(tf!(
                "segment indirilemedi: {}",
                "couldn't download a segment: {}",
                e
            ));
        }
        slots
            .into_iter()
            .map(|m| m.into_inner().unwrap().ok_or_else(|| "eksik segment".to_string()))
            .collect()
    }

    /// wave.sndcdn.com JSON → 0..1 arası `buckets` değer.
    pub fn waveform(&self, url: &str, buckets: usize) -> Res<Vec<f32>> {
        if let Some(path) = url.strip_prefix(files::WAVE) {
            return files::wave(std::path::Path::new(path), buckets);
        }
        #[derive(Deserialize)]
        struct Wave {
            #[serde(default)]
            height: f32,
            samples: Vec<f32>,
        }
        let w: Wave = serde_json::from_str(&self.get_text(url)?).map_err(es)?;
        let peak = if w.height > 0.0 {
            w.height
        } else {
            w.samples.iter().copied().fold(1.0, f32::max)
        };
        let out: Vec<f32> = downsample_max(&w.samples, buckets)
            .into_iter()
            .map(|v| (v / peak).clamp(0.0, 1.0))
            .collect();
        if out.is_empty() {
            return Err("boş dalga formu".into());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Yalnızca şifreli yayınlanan parça: çalınamaz ama kendini "30 sn'lik önizleme" diye göstermez
    #[test]
    fn encrypted_tracks_show_their_real_length() {
        let track = |streams: &[(&str, bool)]| -> Track {
            let media: Vec<Value> = streams
                .iter()
                .map(|(protocol, snipped)| {
                    serde_json::json!({"url": "https://x/y", "preset": "aac_160k", "duration": 30000, "snipped": snipped,
                        "format": {"protocol": protocol, "mime_type": "audio/mp4; codecs=\"mp4a.40.2\""}})
                })
                .collect();
            serde_json::from_value(serde_json::json!({"id": 1, "title": "a", "duration": 30000,
                "full_duration": 215000, "policy": "SNIP", "media": {"transcodings": media}}))
            .unwrap()
        };
        crate::i18n::apply(crate::i18n::LangPref::Turkish);
        let locked = track(&[("ctr-encrypted-hls", true), ("cbc-encrypted-hls", true)]);
        assert!(locked.is_drm_only() && !locked.is_playable() && !locked.is_preview());
        assert_eq!(locked.duration_ms(), 215_000);
        assert_eq!(locked.note(), Some("yalnızca SoundCloud'da"));
        // açık bir önizlemesi olan Go+ parçası eskisi gibi: 30 sn çalar
        let preview = track(&[("ctr-encrypted-hls", true), ("hls", true)]);
        assert!(preview.is_playable() && preview.is_preview());
        assert_eq!(
            (preview.duration_ms(), preview.note()),
            (30_000, Some("önizleme"))
        );
    }

    #[test]
    fn discover_shelves_are_read_defensively() {
        let v: Vec<Value> = serde_json::from_str(
            r#"[
              {"kind":"selection","title":"Haftanın listeleri","items":{"collection":[
                {"kind":"system-playlist","urn":"soundcloud:system-playlists:x","title":"Uzun ad","short_title":"Top 50",
                 "short_description":"Hepsi","calculated_artwork_url":"https://i1.sndcdn.com/a-large.jpg",
                 "permalink_url":"https://soundcloud.com/discover/sets/top"},
                {"kind":"playlist","id":5,"title":"Liste","track_count":3,"user":{"username":"u"}},
                {"kind":"bilinmeyen","id":1}]}},
              {"title":"Boş","items":{"collection":[]}},
              {"title":null},
              {"title":"Düz dizi","items":[{"kind":"user","id":9,"username":"k"}]}
            ]"#,
        )
        .unwrap();
        let s = shelves_of(v);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].entries.len(), 2);
        assert_eq!(s[0].entries[0].title, "Top 50");
        assert!(matches!(s[0].entries[0].kind, EntryKind::Link(_)));
        assert_eq!(s[1].entries[0].kind, EntryKind::User(9));
    }

    #[test]
    fn local_feed_is_newest_first_without_repeats() {
        let t = |id: u64, at: &str| -> Track {
            serde_json::from_str(&format!(r#"{{"id":{id},"title":"x","created_at":"{at}"}}"#)).unwrap()
        };
        let got = merge_newest(
            vec![
                vec![t(1, "2026-01-01T00:00:00Z"), t(2, "2026-05-01T00:00:00Z")],
                vec![t(3, "2026-03-01T00:00:00Z"), t(2, "2026-05-01T00:00:00Z")],
            ],
            10,
        );
        assert_eq!(got.iter().map(|t| t.id).collect::<Vec<_>>(), vec![2, 3, 1]);
        assert!(got[0].posted_at.is_some());
        assert_eq!(merge_newest(vec![got], 2).len(), 2);
    }

    #[test]
    fn flags() {
        let t: Track = serde_json::from_str(
            r#"{"id":1,"downloadable":true,"has_downloads_left":true,"publisher_metadata":{"explicit":true}}"#,
        )
        .unwrap();
        assert!(t.is_explicit() && t.is_downloadable());
        let t: Track =
            serde_json::from_str(r#"{"id":1,"downloadable":true,"has_downloads_left":false}"#).unwrap();
        assert!(!t.is_explicit() && !t.is_downloadable());
    }
}
