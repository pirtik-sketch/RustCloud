//! Rust, yt/parse.rs, YouTube Music yanıtlarını okur. Yanıtlar çizilecek sayfanın kendisidir ve yerleri sık değişir:
//! aranan kutu, yolu tam bilinmeden adıyla bulunur, okunamayan satır atlanır.

use super::{Link, Place, Song};
use crate::sc::{Entry, Track};
use serde_json::Value;

/// Raftaki kart ya da satır
#[derive(Clone)]
pub enum Item {
    Track(Box<Track>),
    Entry(Entry),
}

impl Item {
    pub fn track(self) -> Option<Track> {
        match self {
            Item::Track(t) => Some(*t),
            Item::Entry(_) => None,
        }
    }
}

#[derive(Clone)]
pub struct Shelf {
    pub title: String,
    /// başlığın üstündeki küçük yazı
    pub over: String,
    pub items: Vec<Item>,
    /// satır satır gelen şarkılar (kart değil)
    pub rows: bool,
    pub all: Option<All>,
}

/// Rafın "tümü"
#[derive(Clone)]
pub enum All {
    Page(String),
    Found(super::Kind),
}

/// Ana sayfadaki düğme ya da Keşfet'teki ruh hali
#[derive(Clone, Default)]
pub struct Chip {
    pub title: String,
    pub params: String,
    pub on: bool,
    /// ruh halinin rengi
    pub color: u32,
}

#[derive(Clone, Default)]
pub struct Page {
    pub title: String,
    pub sub: String,
    pub about: String,
    pub art: Option<String>,
    /// aramanın en iyi sonucu
    pub top: Option<Item>,
    pub chips: Vec<Chip>,
    pub shelves: Vec<Shelf>,
    /// devamını getiren anahtar
    pub next: Option<String>,
}

// ---------------------------------------------------------------- küçük okuyucular

fn arr(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// `v`nin içinde adı `name` olan kutular, sırasıyla; bulunanın içine bakılmaz
fn all<'a>(v: &'a Value, name: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => match m.get(name) {
            Some(x) => out.push(x),
            None => m.values().for_each(|x| all(x, name, out)),
        },
        Value::Array(a) => a.iter().for_each(|x| all(x, name, out)),
        _ => {}
    }
}

fn each<'a>(v: &'a Value, name: &str) -> Vec<&'a Value> {
    let mut out = Vec::new();
    all(v, name, &mut out);
    out
}

fn first<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(name).or_else(|| m.values().find_map(|x| first(x, name))),
        Value::Array(a) => a.iter().find_map(|x| first(x, name)),
        _ => None,
    }
}

fn runs(v: &Value) -> &[Value] {
    arr(&v["runs"])
}

fn text(v: &Value) -> Option<String> {
    let s: String = runs(v).iter().filter_map(|r| r["text"].as_str()).collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

/// Kapakların en büyüğü
fn cover(v: &Value) -> Option<String> {
    let list = first(v, "thumbnails")?;
    let best = arr(list)
        .iter()
        .max_by_key(|t| t["width"].as_u64().unwrap_or(0))?;
    let url = best["url"].as_str()?;
    Some(match url.strip_prefix("//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_owned(),
    })
}

/// Tıklanınca açılan sayfa
fn place(nav: &Value) -> Option<Place> {
    if let Some(v) = nav["watchEndpoint"]["videoId"].as_str() {
        return Some(Place::Song(v.to_owned()));
    }
    if let Some(l) = nav["watchPlaylistEndpoint"]["playlistId"].as_str() {
        return Some(Place::List(l.to_owned()));
    }
    let b = &nav["browseEndpoint"];
    Place::of(page_kind(nav)?, b["browseId"].as_str()?)
}

fn page_kind(nav: &Value) -> Option<&str> {
    nav["browseEndpoint"]["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]
        ["pageType"]
        .as_str()
}

/// Bir sayfanın kimliği ve ayarı, türü ne olursa olsun ("tümü" düğmeleri)
fn shelf_url(nav: &Value) -> Option<String> {
    if let Some(p) = place(nav) {
        return Some(p.url());
    }
    let b = &nav["browseEndpoint"];
    let id = b["browseId"].as_str()?.to_owned();
    let params = b["params"].as_str().unwrap_or_default().to_owned();
    Some(Place::Shelf { id, params }.url())
}

/// "3:45", "1:02:03"
fn seconds(s: &str) -> Option<u64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts.iter().try_fold(0u64, |sum, p| {
        let digits = (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| sum * 60 + p.parse::<u64>().unwrap_or(0))
    })
}

/// "1.2M plays", "3,4 Mn görüntüleme", "221 B dinlenme" → sayı
fn plays(s: &str) -> Option<u64> {
    const WORDS: [&str; 4] = ["play", "view", "dinle", "görüntüle"];
    if !WORDS.iter().any(|w| s.contains(w)) {
        return None;
    }
    let s = s.trim_start_matches(|c: char| !c.is_ascii_digit());
    let end = s
        .find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ','))
        .unwrap_or(s.len());
    let (num, rest) = s.split_at(end);
    let unit = rest
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_end_matches('.');
    // Türkçede "B" bin, İngilizcede milyar
    let turkish = s.contains("dinle") || s.contains("görüntüle");
    let scale = match unit {
        "K" => 1e3,
        "B" | "Bin" if turkish => 1e3,
        "M" | "Mn" => 1e6,
        "B" | "Mr" | "Mlyr" => 1e9,
        _ => 1.0,
    };
    let n: f64 = match scale > 1.0 {
        true => num.replace(',', ".").parse().ok()?,
        false => num.replace(['.', ','], "").parse().ok()?,
    };
    Some((n * scale) as u64)
}

fn explicit(badges: &Value) -> bool {
    each(badges, "iconType")
        .iter()
        .any(|i| **i == "MUSIC_EXPLICIT_BADGE")
}

/// Şarkı değil de video mu (klip, kullanıcı yüklemesi)
fn is_clip(parts: &[&Value]) -> bool {
    let kind = parts
        .iter()
        .find_map(|p| first(p, "musicVideoType"))
        .and_then(Value::as_str);
    kind.is_some_and(|k| k != "MUSIC_VIDEO_TYPE_ATV" && !k.contains("PODCAST"))
}

/// Satırın ikinci yarısından okunanlar: "Sanatçı & Sanatçı • Albüm • 3:22"
#[derive(Default)]
struct Byline {
    artists: Vec<Link>,
    album: Option<String>,
    secs: Option<u64>,
    plays: Option<u64>,
}

impl Byline {
    fn read(&mut self, v: &Value) {
        let linked = self.artists.len();
        for r in runs(v) {
            let word = r["text"].as_str().unwrap_or_default();
            let nav = &r["navigationEndpoint"];
            let link = |id: &str| Link {
                name: word.trim().to_owned(),
                id: Some(id.to_owned()),
            };
            match place(nav) {
                Some(Place::Artist(id)) => self.artists.push(link(&id)),
                Some(Place::Album(_)) => self.album = Some(word.trim().to_owned()),
                _ => {
                    self.secs = self.secs.or_else(|| seconds(word));
                    self.plays = self.plays.or_else(|| plays(word));
                }
            }
        }
        if linked == 0 && self.artists.is_empty() {
            // sayfası olmayan sanatçı düz yazıdır: ilk bölüm (türün adı değilse)
            let whole: String = runs(v).iter().filter_map(|r| r["text"].as_str()).collect();
            let name = whole.split('•').map(str::trim).find(|s| {
                let kind = [
                    "Song", "Video", "Şarkı", "Episode", "Bölüm", "Single", "Album", "Albüm", "EP",
                ]
                .contains(s);
                !s.is_empty() && !kind
            });
            let name = name.filter(|n| seconds(n).is_none() && plays(n).is_none());
            self.artists.extend(name.map(|n| Link {
                name: n.to_owned(),
                id: None,
            }));
        }
    }
}

// ---------------------------------------------------------------- satırlar ve kartlar

/// Liste satırı: şarkı, video ya da (aramada) sanatçı, albüm, liste
fn row(r: &Value) -> Option<Item> {
    let col = |i: usize| &r["flexColumns"][i]["musicResponsiveListItemFlexColumnRenderer"]["text"];
    let title = text(col(0))?;
    let art = cover(&r["thumbnail"]);
    let grey = r["musicItemRendererDisplayPolicy"].as_str();
    let named = runs(col(0))
        .iter()
        .find_map(|x| x["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str());
    let played = || match first(&r["overlay"], "playNavigationEndpoint").map(place) {
        Some(Some(Place::Song(v))) => Some(v),
        _ => None,
    };
    let page = place(&r["navigationEndpoint"]).filter(|p| !matches!(p, Place::Song(_)));
    if let Some(p) = page {
        let sub = (1..3)
            .filter_map(|i| text(col(i)))
            .collect::<Vec<_>>()
            .join(" • ");
        return Some(Item::Entry(p.entry(title, sub, art)));
    }
    let own = r["playlistItemData"]["videoId"]
        .as_str()
        .or(named)
        .map(str::to_owned);
    let video = own.or_else(played)?;
    // silinmiş ya da bu ülkede kapalı
    if grey == Some("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT") {
        return None;
    }
    let mut by = Byline::default();
    for i in 1..arr(&r["flexColumns"]).len() {
        by.read(col(i));
    }
    if let Some(fixed) = text(&r["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"]) {
        by.secs = seconds(&fixed).or(by.secs);
    }
    song(
        video,
        title,
        by,
        art,
        explicit(&r["badges"]),
        is_clip(&[&r["overlay"], &r["flexColumns"][0]]),
    )
}

fn song(
    video: String,
    title: String,
    by: Byline,
    art: Option<String>,
    explicit: bool,
    clip: bool,
) -> Option<Item> {
    let still = || format!("https://i.ytimg.com/vi/{video}/mqdefault.jpg");
    let song = Song {
        art: Some(art.unwrap_or_else(still)),
        title,
        artists: by.artists,
        album: by.album,
        secs: by.secs,
        plays: by.plays,
        explicit,
        clip,
        video,
    };
    song.track().map(|t| Item::Track(Box::new(t)))
}

/// Raftaki kare (ya da yuvarlak) kart
fn card(r: &Value) -> Option<Item> {
    let title = text(&r["title"])?;
    let art = cover(&r["thumbnailRenderer"]);
    let nav = &r["navigationEndpoint"];
    match place(nav)? {
        Place::Song(v) => {
            let mut by = Byline::default();
            by.read(&r["subtitle"]);
            song(v, title, by, art, explicit(&r["subtitleBadges"]), is_clip(&[nav]))
        }
        p => Some(Item::Entry(p.entry(
            title,
            text(&r["subtitle"]).unwrap_or_default(),
            art,
        ))),
    }
}

/// Radyo ve sıra satırı
fn queued(r: &Value) -> Option<Track> {
    let mut by = Byline::default();
    by.read(&r["longBylineText"]);
    by.secs = text(&r["lengthText"]).and_then(|l| seconds(&l)).or(by.secs);
    let clip = is_clip(&[&r["navigationEndpoint"]]);
    let art = cover(&r["thumbnail"]);
    let video = r["videoId"].as_str()?.to_owned();
    song(video, text(&r["title"])?, by, art, explicit(&r["badges"]), clip)?.track()
}

fn items(v: &[Value]) -> Vec<Item> {
    v.iter()
        .filter_map(|i| {
            match (
                &i["musicTwoRowItemRenderer"],
                &i["musicResponsiveListItemRenderer"],
            ) {
                (Value::Null, Value::Null) => None,
                (Value::Null, r) => row(r),
                (c, _) => card(c),
            }
        })
        .collect()
}

/// Kutunun devam anahtarı
fn token(shelf: &Value) -> Option<String> {
    let old = shelf["continuations"][0]["nextContinuationData"]["continuation"].as_str();
    let last = arr(&shelf["contents"]).last().and_then(last_token);
    old.map(str::to_owned).or(last)
}

fn last_token(item: &Value) -> Option<String> {
    let c = first(&item["continuationItemRenderer"], "continuationCommand")?;
    c["token"].as_str().map(str::to_owned)
}

// ---------------------------------------------------------------- sayfalar

/// Raflardan oluşan sayfa: ana sayfa, devamı, ruh hali, listeler
pub fn page(v: &Value) -> Page {
    let list = first(v, "sectionListRenderer").or_else(|| first(v, "sectionListContinuation"));
    let list = list.unwrap_or(&Value::Null);
    let chips = each(&list["header"], "chipCloudChipRenderer");
    let chips = chips.into_iter().filter_map(|c| {
        let on = c["isSelected"] == true;
        let nav = if on {
            &c["onDeselectedCommand"]
        } else {
            &c["navigationEndpoint"]
        };
        Some(Chip {
            title: text(&c["text"])?,
            params: nav["browseEndpoint"]["params"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            on,
            color: 0,
        })
    });
    Page {
        title: first(&v["header"], "title").and_then(text).unwrap_or_default(),
        chips: chips.collect(),
        shelves: arr(&list["contents"]).iter().filter_map(shelf).collect(),
        next: token(list),
        ..Page::default()
    }
}

fn shelf(s: &Value) -> Option<Shelf> {
    let c = &s["musicCarouselShelfRenderer"];
    let r = if c.is_null() { &s["musicShelfRenderer"] } else { c };
    let items = items(arr(&r["contents"]));
    if items.is_empty() {
        return None;
    }
    let h = &r["header"]["musicCarouselShelfBasicHeaderRenderer"];
    let title = text(&h["title"])
        .or_else(|| text(&r["title"]))
        .unwrap_or_default();
    let links = [
        &h["moreContentButton"]["buttonRenderer"]["navigationEndpoint"],
        &h["title"]["runs"][0]["navigationEndpoint"],
        &r["bottomEndpoint"],
        &r["title"]["runs"][0]["navigationEndpoint"],
    ];
    Some(Shelf {
        title,
        over: text(&h["strapline"]).unwrap_or_default(),
        items,
        rows: first(&r["contents"], "musicResponsiveListItemRenderer").is_some(),
        all: links.iter().find_map(|n| shelf_url(n)).map(All::Page),
    })
}

/// Izgara sayfası: yeni albümler, sanatçının bütün albümleri
pub fn grid(v: &Value) -> Vec<Item> {
    each(v, "gridRenderer")
        .iter()
        .flat_map(|g| items(arr(&g["items"])))
        .collect()
}

/// "Ruh halleri ve türler" düğmeleri
pub fn moods(v: &Value) -> Vec<Chip> {
    let buttons = each(v, "musicNavigationButtonRenderer");
    let chip = |b: &Value| {
        Some(Chip {
            title: text(&b["buttonText"])?,
            params: b["clickCommand"]["browseEndpoint"]["params"].as_str()?.to_owned(),
            on: false,
            color: b["solid"]["leftStripeColor"].as_u64().unwrap_or(0) as u32,
        })
    };
    let mut out: Vec<Chip> = Vec::new();
    for c in buttons.into_iter().filter_map(chip) {
        // kişiye özel bölüm aynı düğmeleri başta bir daha verir
        if out.iter().all(|x| x.params != c.params) {
            out.push(c);
        }
    }
    out
}

pub fn artist(v: &Value) -> Option<Page> {
    let h = &v["header"];
    let h = [
        "musicImmersiveHeaderRenderer",
        "musicVisualHeaderRenderer",
        "musicHeaderRenderer",
    ]
    .iter()
    .map(|k| &h[*k])
    .find(|h| !h.is_null())?;
    let count = ["monthlyListenerCount", "subscriberCountText"];
    let sub = count
        .iter()
        .find_map(|k| first(h, k).and_then(text))
        .unwrap_or_default();
    let about = text(&h["description"]).or_else(|| {
        let d = first(&v["contents"], "musicDescriptionShelfRenderer")?;
        text(&d["description"])
    });
    Some(Page {
        title: text(&h["title"])?,
        sub,
        about: about.unwrap_or_default(),
        art: cover(&h["thumbnail"]).or_else(|| cover(&h["foregroundThumbnail"])),
        shelves: page(v).shelves,
        ..Page::default()
    })
}

/// Arama yanıtı: bütün satırlar tek rafta
pub fn results(v: &Value) -> Page {
    let rows = each(v, "musicResponsiveListItemRenderer");
    let items: Vec<Item> = rows.into_iter().filter_map(row).collect();
    let old = first(v, "nextContinuationData").and_then(|c| c["continuation"].as_str());
    let new = || first(v, "continuationCommand").and_then(|c| c["token"].as_str());
    let next = old.or_else(new).map(str::to_owned);
    let shelf = Shelf {
        title: String::new(),
        over: String::new(),
        rows: items.iter().any(|i| matches!(i, Item::Track(_))),
        items,
        all: None,
    };
    Page {
        next: next.filter(|_| !shelf.items.is_empty()),
        shelves: if shelf.items.is_empty() {
            Vec::new()
        } else {
            vec![shelf]
        },
        ..Page::default()
    }
}

/// Aramanın başındaki büyük kart
pub fn top(v: &Value) -> Option<Item> {
    let r = first(v, "musicCardShelfRenderer")?;
    let nav = &r["title"]["runs"][0]["navigationEndpoint"];
    let nav = if nav.is_null() { &r["onTap"] } else { nav };
    let (title, art) = (text(&r["title"])?, cover(&r["thumbnail"]));
    match place(nav)? {
        Place::Song(video) => {
            let mut by = Byline::default();
            by.read(&r["subtitle"]);
            song(
                video,
                title,
                by,
                art,
                explicit(&r["subtitleBadges"]),
                is_clip(&[nav]),
            )
        }
        p => Some(Item::Entry(p.entry(
            title,
            text(&r["subtitle"]).unwrap_or_default(),
            art,
        ))),
    }
}

pub fn suggestions(v: &Value) -> Vec<String> {
    let all = each(v, "searchSuggestionRenderer");
    all.iter()
        .filter_map(|s| text(&s["suggestion"]))
        .take(8)
        .collect()
}

/// Radyo ya da sorulan videolar; şarkının klibi ikinci seçenek olarak gelir, alınmaz
pub fn queue(v: &Value) -> Vec<Track> {
    let mut boxes = Vec::new();
    queue_rows(v, &mut boxes);
    boxes.into_iter().filter_map(queued).collect()
}

fn queue_rows<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => {
            if let Some(r) = m.get("playlistPanelVideoRenderer") {
                out.push(r);
            } else if let Some(w) = m.get("playlistPanelVideoWrapperRenderer") {
                queue_rows(&w["primaryRenderer"], out);
            } else {
                m.values().for_each(|x| queue_rows(x, out));
            }
        }
        Value::Array(a) => a.iter().for_each(|x| queue_rows(x, out)),
        _ => {}
    }
}

pub fn album(v: &Value) -> Option<(String, Vec<Track>)> {
    let h = first(v, "musicResponsiveHeaderRenderer")?;
    let title = text(&h["title"])?;
    let art = cover(&h["thumbnail"]).map(|a| super::sized(&a, 300));
    let mut by = Byline::default();
    by.read(&h["straplineTextOne"]);
    // raflardaki öteki albümler değil, yalnızca albümün satırları
    let shelf = first(&v["contents"], "musicShelfRenderer")?;
    let tracks = items(arr(&shelf["contents"])).into_iter().filter_map(Item::track);
    let owner = super::user_of(&by.artists);
    let tracks = tracks.map(|mut t| {
        // satır, başlıkta yazanı tekrarlamaz
        if t.artist().is_empty() {
            t.user = owner.clone();
            if let (Some(p), Some(u)) = (&mut t.publisher_metadata, &owner) {
                p.artist = Some(u.username.clone());
            }
        }
        t.artwork_url = art.clone().or(t.artwork_url);
        t
    });
    let tracks: Vec<Track> = tracks.collect();
    Some((title, tracks))
}

pub fn list(v: &Value) -> Option<(String, Vec<Track>, Option<String>)> {
    let h = first(v, "musicResponsiveHeaderRenderer").or_else(|| first(v, "musicDetailHeaderRenderer"))?;
    let title = text(&h["title"])?;
    let shelf = first(&v["contents"], "musicPlaylistShelfRenderer")
        .or_else(|| first(&v["contents"], "musicShelfRenderer"))
        .unwrap_or(&Value::Null);
    let rows = items(arr(&shelf["contents"])).into_iter().filter_map(Item::track);
    Some((title, rows.collect(), token(shelf)))
}

pub fn list_more(v: &Value) -> (Vec<Track>, Option<String>) {
    let added = first(v, "continuationItems").map_or(&[][..], arr);
    if !added.is_empty() {
        let rows = items(added).into_iter().filter_map(Item::track).collect();
        return (rows, added.last().and_then(last_token));
    }
    let c = &v["continuationContents"];
    let shelf = c["musicPlaylistShelfContinuation"]
        .as_object()
        .map(|_| &c["musicPlaylistShelfContinuation"]);
    let shelf = shelf.unwrap_or(&c["musicShelfContinuation"]);
    let rows = items(arr(&shelf["contents"])).into_iter().filter_map(Item::track);
    (rows.collect(), token(shelf))
}
