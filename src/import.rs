//! Rust, import.rs, başka yerden liste aktarma — herkese açık Spotify/YouTube bağlantısı, CSV (Exportify, TuneMyMusic),
//! M3U ya da "Sanatçı - Şarkı" satırları okunur; her şarkı SoundCloud'da aranıp en iyi eşleşme seçilir.
//! Hesap gerekmez: sonuç yerel listeye kaydedilir.

use crate::lyrics::{clean_title, is_retimed, norm, similarity};
use crate::sc::{Res, Sc, Track};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;

/// Tek seferde en fazla bu kadar şarkı aktarılır
pub const MAX: usize = 500;
const WORKERS: usize = 3;
/// Bunun üstü "eminim", altı kullanıcıya sorulur
pub const SURE: f32 = 0.72;
const MIN: f32 = 0.42;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub artist: String,
    pub title: String,
    /// bilinmiyorsa 0
    pub ms: u64,
}

impl Item {
    pub fn query(&self) -> String {
        format!("{} {}", self.artist, clean_title(&self.title))
            .trim()
            .to_owned()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// tür (track/playlist/album) ve kimlik
    Spotify(String, String),
    YtList(String),
    YtVideo(String),
}

fn id_after<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let i = url.find(key)? + key.len();
    let rest = &url[i..];
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(rest.len());
    (end >= 5).then(|| &rest[..end])
}

/// Başka bir müzik servisinin bağlantısı mı
pub fn detect(input: &str) -> Option<Source> {
    let u = input.trim();
    if u.contains(char::is_whitespace) || !u.contains("://") && !u.starts_with("spotify:") {
        return None;
    }
    for kind in ["track", "playlist", "album"] {
        let id = if u.contains("open.spotify.com/") {
            id_after(u, &format!("/{kind}/"))
        } else {
            u.strip_prefix(&format!("spotify:{kind}:"))
        };
        if let Some(id) = id {
            return Some(Source::Spotify(kind.into(), id.into()));
        }
    }
    if u.contains("youtube.com/") || u.contains("youtu.be/") {
        if u.contains("/playlist") {
            return id_after(u, "list=").map(|s| Source::YtList(s.into()));
        }
        let v = id_after(u, "v=").or_else(|| id_after(u, "youtu.be/"));
        return v.map(|s| Source::YtVideo(s.into()));
    }
    None
}

// ---------------------------------------------------------------- metin biçimleri

fn split_line(line: &str) -> Option<Item> {
    // "12. " / "12) " sıra numarası
    let l = line.trim();
    let digits = l.chars().take_while(|c| c.is_ascii_digit()).count();
    let l = if digits > 0 && digits <= 4 {
        let rest = &l[digits..];
        rest.strip_prefix(['.', ')'])
            .map_or(l, |r| if r.starts_with(' ') { r.trim() } else { l })
    } else {
        l
    };
    if l.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return None;
    }
    for sep in [" - ", " – ", " — ", "\t"] {
        if let Some((a, t)) = l.split_once(sep) {
            if !a.trim().is_empty() && !t.trim().is_empty() {
                return Some(Item {
                    artist: a.trim().to_owned(),
                    title: t.trim().to_owned(),
                    ms: 0,
                });
            }
        }
    }
    Some(Item {
        artist: String::new(),
        title: l.to_owned(),
        ms: 0,
    })
}

/// Tırnaklı alanları bilen CSV çözücü
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or("");
    let sep = if first.matches(';').count() > first.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                cell.push('"');
                it.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn parse_csv(text: &str) -> Option<Vec<Item>> {
    let rows = csv_rows(text);
    let head: Vec<String> = rows.first()?.iter().map(|h| norm(h)).collect();
    let find = |keys: &[&str]| keys.iter().find_map(|k| head.iter().position(|h| h == k));
    let title = find(&[
        "track name",
        "title",
        "song",
        "name",
        "sarki",
        "sarki adi",
        "parca",
        "baslik",
    ])?;
    let artist = find(&[
        "artist name s",
        "artist name",
        "artist",
        "artists",
        "sanatci",
        "sanatci adi",
    ])?;
    let ms = find(&["track duration ms", "duration ms"]);
    let out = rows[1..]
        .iter()
        .filter_map(|r| {
            let t = r.get(title)?.trim();
            if t.is_empty() {
                return None;
            }
            Some(Item {
                artist: r.get(artist).map_or("", |s| s.trim()).to_owned(),
                title: t.to_owned(),
                ms: ms
                    .and_then(|i| r.get(i))
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(0),
            })
        })
        .collect();
    Some(out)
}

/// Yapıştırılan metin ya da dosya içeriği → şarkılar
pub fn parse_text(text: &str) -> Vec<Item> {
    let text = text.trim_start_matches('\u{feff}').trim();
    let mut out = if text.starts_with("#EXTM3U") {
        text.lines()
            .filter_map(|l| {
                let (len, name) = l.strip_prefix("#EXTINF:")?.split_once(',')?;
                let secs: f64 = len.split_whitespace().next()?.parse().unwrap_or(0.0);
                let mut i = split_line(name)?;
                i.ms = (secs.max(0.0) * 1000.0) as u64;
                Some(i)
            })
            .collect()
    } else if let Some(v) = parse_csv(text) {
        v
    } else {
        text.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .filter_map(split_line)
            .collect()
    };
    let mut seen = std::collections::HashSet::new();
    out.retain(|i| seen.insert((norm(&i.artist), norm(&i.title))));
    out.truncate(MAX);
    out
}

// ---------------------------------------------------------------- bağlantılar

/// JSON ağacında `f`nin Some döndürdüğü tüm düğümler (belge sırasıyla)
fn walk<T>(v: &Value, f: &mut impl FnMut(&Value) -> Option<T>, out: &mut Vec<T>) {
    if let Some(x) = f(v) {
        out.push(x);
        return;
    }
    match v {
        Value::Array(a) => a.iter().for_each(|x| walk(x, f, out)),
        Value::Object(m) => m.values().for_each(|x| walk(x, f, out)),
        _ => {}
    }
}

/// Betik içindeki `marker`dan sonra gelen ilk JSON nesnesi (süslü parantez dengesiyle)
fn json_after(html: &str, marker: &str) -> Option<Value> {
    let from = html.find(marker)? + marker.len();
    let start = from + html[from..].find('{')?;
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    for (i, b) in html[start..].bytes().enumerate() {
        if in_str {
            match b {
                _ if esc => esc = false,
                b'\\' => esc = true,
                b'"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return serde_json::from_str(&html[start..start + i + 1]).ok();
                }
            }
            _ => {}
        }
    }
    None
}

/// Spotify'ın herkese açık "embed" sayfası → (liste adı, şarkılar)
fn parse_spotify(html: &str) -> Option<(String, Vec<Item>)> {
    let v = json_after(html, "__NEXT_DATA__")?;
    let mut lists = Vec::new();
    walk(
        &v,
        &mut |x| {
            let list = x.get("trackList")?.as_array()?;
            let name = x["name"].as_str().or(x["title"].as_str()).unwrap_or("Spotify");
            let items: Vec<Item> = list
                .iter()
                .filter_map(|t| {
                    Some(Item {
                        artist: t["subtitle"].as_str().unwrap_or("").replace('\u{a0}', " "),
                        title: t["title"].as_str().filter(|s| !s.is_empty())?.to_owned(),
                        ms: t["duration"].as_u64().unwrap_or(0),
                    })
                })
                .collect();
            Some((name.to_owned(), items))
        },
        &mut lists,
    );
    if let Some(l) = lists.into_iter().find(|l| !l.1.is_empty()) {
        return Some(l);
    }
    // tek şarkı sayfası: entity.title + entity.artists[].name
    let mut one = Vec::new();
    walk(
        &v,
        &mut |x| {
            let artists = x.get("artists")?.as_array()?;
            let title = x["title"].as_str().or(x["name"].as_str())?.to_owned();
            let names: Vec<&str> = artists.iter().filter_map(|a| a["name"].as_str()).collect();
            Some(Item {
                artist: names.join(", "),
                title,
                ms: x["duration"].as_u64().unwrap_or(0),
            })
        },
        &mut one,
    );
    one.into_iter().next().map(|i| (i.title.clone(), vec![i]))
}

fn yt_item(title: &str, by: &str, ms: u64) -> Item {
    let by = by.trim_end_matches(" - Topic").trim();
    let (artist, title) = crate::util::split_artist_title(title, by);
    Item { artist, title, ms }
}

/// YouTube oynatma listesi sayfası → (ad, şarkılar); sayfa en çok ~100 öğe taşır
fn parse_yt_list(html: &str) -> Option<(String, Vec<Item>)> {
    let v = json_after(html, "ytInitialData")?;
    let text = |x: &Value| {
        x["simpleText"]
            .as_str()
            .or(x["runs"][0]["text"].as_str())
            .or(x["content"].as_str())
            .map(str::to_owned)
    };
    let mut items = Vec::new();
    walk(
        &v,
        &mut |x| {
            if let Some(r) = x.get("playlistVideoRenderer") {
                let secs: u64 = r["lengthSeconds"]
                    .as_str()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                let by = text(&r["shortBylineText"]).unwrap_or_default();
                return Some(yt_item(&text(&r["title"])?, &by, secs * 1000));
            }
            // yeni sayfa düzeni
            let m = &x.get("lockupViewModel")?["metadata"]["lockupMetadataViewModel"];
            let mut by = Vec::new();
            walk(
                &m["metadata"],
                &mut |p| p.get("text")?["content"].as_str().map(str::to_owned),
                &mut by,
            );
            Some(yt_item(
                &text(&m["title"])?,
                by.first().map_or("", |s| s.as_str()),
                0,
            ))
        },
        &mut items,
    );
    items.truncate(MAX);
    let name = v["metadata"]["playlistMetadataRenderer"]["title"]
        .as_str()
        .unwrap_or("YouTube")
        .to_owned();
    (!items.is_empty()).then_some((name, items))
}

/// Bağlantıdaki listeyi oku → (ad, şarkılar)
pub fn fetch(sc: &Sc, src: &Source) -> Res<(String, Vec<Item>)> {
    let unreadable = || {
        t!(
            "bu bağlantı okunamadı; liste herkese açık olmalı. Olmazsa şarkıları metin ya da CSV olarak yapıştır",
            "couldn't read this link; the playlist must be public. Otherwise paste the songs as text or CSV"
        )
        .to_owned()
    };
    match src {
        Source::Spotify(kind, id) => {
            let html = sc.get_page(&format!("https://open.spotify.com/embed/{kind}/{id}"))?;
            parse_spotify(&html).ok_or_else(unreadable)
        }
        Source::YtList(id) => {
            let html = sc.get_page(&format!("https://www.youtube.com/playlist?list={id}&hl=en"))?;
            parse_yt_list(&html).ok_or_else(unreadable)
        }
        Source::YtVideo(id) => {
            let url = format!("https://www.youtube.com/watch?v={id}");
            let v = sc
                .get_json(
                    "https://www.youtube.com/oembed",
                    &[("format", "json"), ("url", &url)],
                )?
                .ok_or_else(unreadable)?;
            let title = v["title"].as_str().ok_or_else(unreadable)?;
            let i = yt_item(title, v["author_name"].as_str().unwrap_or(""), 0);
            Ok((i.title.clone(), vec![i]))
        }
    }
}

// ---------------------------------------------------------------- eşleştirme

/// SoundCloud parçasının aranan şarkı olma olasılığı, 0..1
pub fn score(want: &Item, t: &Track) -> f32 {
    let (artist, title) = t.scrobble_names();
    let want_title = clean_title(&want.title);
    let title_sim = similarity(&want_title, &clean_title(&title)).max(
        // "Sanatçı - Ad" başlığında yükleyen farklı olabilir
        similarity(&format!("{} {want_title}", want.artist), &clean_title(t.title())),
    );
    if title_sim < 0.4 {
        return 0.0;
    }
    let artist_sim = if want.artist.is_empty() {
        0.6
    } else {
        // "A, B" biçiminde birden çok sanatçı: birinin tutması yeter
        want.artist
            .split([',', '&', ';'])
            .map(|a| {
                similarity(a, &artist)
                    .max(similarity(a, t.artist()))
                    .max(if contains_words(t.title(), a) { 0.9 } else { 0.0 })
            })
            .fold(0.0, f32::max)
    };
    let len = if want.ms == 0 || t.duration_ms() == 0 {
        0.6
    } else {
        let d = (want.ms as f32 - t.duration_ms() as f32).abs() / 1000.0;
        (1.0 - (d - 2.0).max(0.0) / 25.0).clamp(0.0, 1.0)
    };
    let mut s = title_sim * 0.48 + artist_sim * 0.32 + len * 0.2;
    // istenmeyen sürümler: aranan adda yoksa puan kırılır
    let (have, asked) = (norm(t.title()), norm(&want.title));
    for w in [
        "remix",
        "cover",
        "karaoke",
        "instrumental",
        "live",
        "mashup",
        "edit",
        "8d",
        "bootleg",
    ] {
        let has = |s: &str| s.split(' ').any(|x| x == w);
        if has(&have) != has(&asked) {
            s -= 0.16;
        }
    }
    if is_retimed(t.title()) != is_retimed(&want.title) {
        s -= 0.2;
    }
    if t.is_preview() {
        s -= 0.1;
    }
    if !t.is_playable() {
        s -= 0.35;
    }
    s.clamp(0.0, 1.0)
}

fn contains_words(hay: &str, needle: &str) -> bool {
    let (h, n) = (format!(" {} ", norm(hay)), norm(needle));
    !n.is_empty() && h.contains(&format!(" {n} "))
}

/// Adaylardan en iyisi; eşit gibi duranlarda daha çok dinlenen
pub fn best(want: &Item, list: Vec<Track>) -> Option<(f32, Track)> {
    list.into_iter()
        .map(|t| (score(want, &t), t))
        .filter(|(s, _)| *s >= MIN)
        .max_by(|a, b| {
            let pop = |t: &Track| ((t.playback_count.unwrap_or(0) + 1) as f32).log10() * 0.008;
            (a.0 + pop(&a.1)).total_cmp(&(b.0 + pop(&b.1)))
        })
}

/// Bir şarkının sonucu
#[derive(Clone)]
pub struct Match {
    pub item: Item,
    pub found: Option<Track>,
    pub score: f32,
    /// listeye eklensin mi (kullanıcı değiştirebilir)
    pub take: bool,
}

/// Tüm şarkıları ara; `done` ilerlemeyi gösterir, `cancel` yarıda keser. Sıra korunur.
pub fn run(sc: &Sc, items: &[Item], done: &AtomicUsize, cancel: &AtomicBool) -> Vec<Match> {
    let slots: Vec<Mutex<Option<Match>>> = items.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..WORKERS.min(items.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                if i >= items.len() || cancel.load(Relaxed) {
                    return;
                }
                let item = &items[i];
                let mut hit = sc.search(&item.query(), 0).ok().and_then(|l| best(item, l));
                if hit.is_none() && !item.artist.is_empty() {
                    let only = clean_title(&item.title);
                    hit = sc.search(&only, 0).ok().and_then(|l| best(item, l));
                }
                let score = hit.as_ref().map_or(0.0, |h| h.0);
                *slots[i].lock().unwrap() = Some(Match {
                    item: item.clone(),
                    found: hit.map(|h| h.1),
                    score,
                    take: score >= SURE,
                });
                done.fetch_add(1, Relaxed);
                std::thread::sleep(Duration::from_millis(60)); // sunucuyu yorma
            });
        }
    });
    slots
        .into_iter()
        .filter_map(|m| m.into_inner().unwrap())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, by: &str, secs: u64) -> Track {
        serde_json::from_str(&format!(
            r#"{{"id":1,"title":"{title}","duration":{},"user":{{"id":2,"username":"{by}"}},
            "media":{{"transcodings":[{{"url":"u","preset":"aac_160k","snipped":false,
            "format":{{"protocol":"hls","mime_type":"audio/mp4"}}}}]}}}}"#,
            secs * 1000
        ))
        .unwrap()
    }

    #[test]
    fn links_are_recognised() {
        assert_eq!(
            detect("https://open.spotify.com/intl-tr/playlist/37i9dQZF1DXcBWIGoYBM5M?si=x"),
            Some(Source::Spotify(
                "playlist".into(),
                "37i9dQZF1DXcBWIGoYBM5M".into()
            ))
        );
        assert_eq!(
            detect("spotify:track:4uLU6hMCjMI75M1A2tKUQC"),
            Some(Source::Spotify("track".into(), "4uLU6hMCjMI75M1A2tKUQC".into()))
        );
        assert_eq!(
            detect("https://music.youtube.com/playlist?list=PL_ab-12345&x=1"),
            Some(Source::YtList("PL_ab-12345".into()))
        );
        assert_eq!(
            detect("https://youtu.be/dQw4w9WgXcQ?t=3"),
            Some(Source::YtVideo("dQw4w9WgXcQ".into()))
        );
        assert_eq!(
            detect("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDx"),
            Some(Source::YtVideo("dQw4w9WgXcQ".into()))
        );
        assert_eq!(detect("https://soundcloud.com/a/b"), None);
        assert_eq!(detect("tarkan kuzu kuzu"), None);
    }

    #[test]
    fn plain_lines_and_numbers() {
        let v = parse_text("1. Tarkan - Kuzu Kuzu\n\n2) Sezen Aksu – Geri Dön\nSadece Ad\nTarkan - KUZU KUZU\n99 Luftballons - Nena");
        assert_eq!(v.len(), 4); // yinelenen düştü
        assert_eq!(
            (v[0].artist.as_str(), v[0].title.as_str()),
            ("Tarkan", "Kuzu Kuzu")
        );
        assert_eq!(v[1].title, "Geri Dön");
        assert_eq!((v[2].artist.as_str(), v[2].title.as_str()), ("", "Sadece Ad"));
        assert_eq!(v[3].artist, "99 Luftballons"); // sayı addan koparılmaz
    }

    #[test]
    fn csv_and_m3u() {
        let v = parse_text(
            "\u{feff}Track URI,Track Name,Album Name,Artist Name(s),Duration (ms)\r\nspotify:1,\"Aşk, Bitti\",Albüm,\"A, B\",210000\r\nx,\"Tırnak \"\"içi\"\"\",y,C,1\r\n",
        );
        assert_eq!(v.len(), 2);
        assert_eq!(
            v[0],
            Item {
                artist: "A, B".into(),
                title: "Aşk, Bitti".into(),
                ms: 210_000
            }
        );
        assert_eq!(v[1].title, "Tırnak \"içi\"");
        let m = parse_text("#EXTM3U\n#EXTINF:215,Tarkan - Dudu\nfile.mp3\n");
        assert_eq!((m[0].title.as_str(), m[0].ms), ("Dudu", 215_000));
    }

    #[test]
    fn page_json_is_walked() {
        let html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"x":[{"entity":{"name":"Yaz \"}\" Listesi","trackList":[{"title":"A","subtitle":"B, C","duration":1000},{"title":"","subtitle":"x"}]}}]}}</script>"#;
        let (name, v) = parse_spotify(html).unwrap();
        assert_eq!((name.as_str(), v.len()), ("Yaz \"}\" Listesi", 1));
        assert_eq!(v[0].ms, 1000);
        let one = r#"__NEXT_DATA__">{"e":{"title":"Ad","duration":5,"artists":[{"name":"X"},{"name":"Y"}]}}"#;
        assert_eq!(parse_spotify(one).unwrap().1[0].artist, "X, Y");
        let yt = r#"var ytInitialData = {"c":[{"playlistVideoRenderer":{"title":{"runs":[{"text":"Tarkan - Yolla"}]},"shortBylineText":{"runs":[{"text":"Kanal"}]},"lengthSeconds":"200"}},{"playlistVideoRenderer":{"title":{"runs":[{"text":"Dudu"}]},"shortBylineText":{"runs":[{"text":"Tarkan - Topic"}]}}},{"lockupViewModel":{"metadata":{"lockupMetadataViewModel":{"title":{"content":"Kış Güneşi"},"metadata":{"r":[{"text":{"content":"Tarkan"}}]}}}}}],"metadata":{"playlistMetadataRenderer":{"title":"Liste"}}};</script>"#;
        let (name, v) = parse_yt_list(yt).unwrap();
        assert_eq!((name.as_str(), v.len()), ("Liste", 3));
        assert_eq!((v[0].artist.as_str(), v[0].ms), ("Tarkan", 200_000));
        assert_eq!((v[1].artist.as_str(), v[1].title.as_str()), ("Tarkan", "Dudu"));
        assert_eq!(
            (v[2].artist.as_str(), v[2].title.as_str()),
            ("Tarkan", "Kış Güneşi")
        );
        assert!(parse_yt_list("yok").is_none());
    }

    #[test]
    fn the_original_beats_other_versions() {
        let want = Item {
            artist: "Tarkan".into(),
            title: "Kuzu Kuzu".into(),
            ms: 230_000,
        };
        let s = |t: &str, by: &str, d: u64| score(&want, &track(t, by, d));
        let orig = s("Kuzu Kuzu", "Tarkan", 231);
        let upload = s("Tarkan - Kuzu Kuzu", "muzikarsivi", 232);
        let remix = s("Tarkan - Kuzu Kuzu (Remix)", "dj", 200);
        let slowed = s("Tarkan - Kuzu Kuzu (slowed)", "x", 280);
        assert!(orig >= SURE && upload >= SURE, "{orig} {upload}");
        assert!(remix < upload && slowed < upload);
        assert_eq!(s("Bambaşka", "Tarkan", 230), 0.0);
        let list = vec![
            track("Tarkan - Kuzu Kuzu (Remix)", "dj", 200),
            track("Kuzu Kuzu", "Tarkan", 231),
        ];
        assert_eq!(best(&want, list).unwrap().1.artist(), "Tarkan");
    }
}
