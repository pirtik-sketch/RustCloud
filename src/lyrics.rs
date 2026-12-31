//! Rust, lyrics.rs, şarkı sözleri — LRCLIB (lrclib.net, ücretsiz ve açık), LRC ve kelime zamanlı "lyricsfile"
//! ayrıştırma, eşleştirme, disk önbelleği. SoundCloud başlıkları dağınık olduğu için ad temizlenir; "slowed"/"sped up"
//! sürümlerde zaman damgaları parçanın süresine göre ölçeklenir. Bulunan sözler, zaman kaydırması, ölçek ve çeviri
//! lyrics/<id>.json'da saklanır.

use crate::sc::{Res, Sc, Track};
use crate::translate::Translated;
use crate::yaml;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const API: &str = "https://lrclib.net/api";
/// "Bulunamadı" sonucu bu kadar süre sonra yeniden denenir
const RETRY_AFTER: i64 = 7 * 86_400;
/// Satır zamanlı sözün kelime kelime zamanlanmış hali çıkmış mı diye bakma aralığı
const WORDS_AGAIN: i64 = 30 * 86_400;
/// Eşleşme puanı bunun altındaysa söz gösterilmez (yanlış şarkının sözü, hiç söz olmamasından kötü)
const MIN_SCORE: f32 = 0.62;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub ms: u64,
    pub text: String,
    /// söylenip bittiği an; 0 = bilinmiyor (sonraki kelimeye kadar sürer)
    #[serde(default)]
    pub end: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub ms: u64,
    pub text: String,
    /// kelime zamanları (kaynakta varsa)
    #[serde(default)]
    pub words: Vec<Word>,
    /// satırın bittiği an; 0 = bilinmiyor
    #[serde(default)]
    pub end: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub id: u64,
    pub track: String,
    pub artist: String,
    /// kaynaktaki kaydın süresi, saniye
    pub duration: f64,
    pub synced: bool,
    pub instrumental: bool,
    pub lines: Vec<Line>,
}

impl Lyrics {
    /// Kelimelerin de zamanı var mı
    pub fn word_timed(&self) -> bool {
        self.lines.iter().any(|l| l.words.len() > 1)
    }
}

/// Diskteki kayıt: sözler + bu parçaya özel ayarlar
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stored {
    pub lyrics: Option<Lyrics>,
    pub offset_ms: i64,
    pub scale: f32,
    /// kaydedildiği an, unix sn
    pub at: i64,
    /// kelime zamanları en son ne zaman arandı, unix sn
    pub words_at: i64,
    /// satırların çevirisi
    pub translated: Option<Translated>,
}

impl Default for Stored {
    fn default() -> Self {
        Self {
            lyrics: None,
            offset_ms: 0,
            scale: 1.0,
            at: 0,
            words_at: 0,
            translated: None,
        }
    }
}

impl Stored {
    /// Bu sözlerin kelime kelime zamanlanmış hali aranmalı mı
    pub fn wants_words(&self, now: i64) -> bool {
        let lines_only = |l: &Lyrics| l.id > 0 && l.synced && !l.word_timed();
        self.lyrics.as_ref().is_some_and(lines_only) && now - self.words_at > WORDS_AGAIN
    }

    /// Çalan konumun (ms) söz zamanındaki karşılığı
    pub fn lyric_ms(&self, pos_ms: u64) -> i64 {
        let s = if self.scale.is_finite() && self.scale > 0.1 {
            self.scale as f64
        } else {
            1.0
        };
        ((pos_ms as f64 + self.offset_ms as f64) / s) as i64
    }

    /// Söz zamanının (ms) parçadaki konumu — satıra tıklayınca sarmak için
    pub fn track_ms(&self, lyric_ms: u64) -> u64 {
        (lyric_ms as f64 * self.scale as f64 - self.offset_ms as f64).max(0.0) as u64
    }
}

// ---------------------------------------------------------------- LRC

/// "mm:ss", "mm:ss.xx" ya da "mm:ss:xx" → ms
fn stamp(s: &str) -> Option<u64> {
    let (m, rest) = s.trim().split_once(':')?;
    let m: u64 = m.trim().parse().ok()?;
    let (sec, frac) = match rest.split_once(['.', ':']) {
        Some((a, b)) => (a, b),
        None => (rest, ""),
    };
    let sec: u64 = sec.trim().parse().ok()?;
    if m > 600 || sec > 59 {
        return None;
    }
    let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).take(3).collect();
    let ms = if digits.is_empty() {
        0
    } else {
        digits.parse::<u64>().ok()? * 10u64.pow(3 - digits.len() as u32)
    };
    Some((m * 60 + sec) * 1000 + ms)
}

/// Satır içindeki "<mm:ss.xx>" kelime damgalarını ayırır → (düz metin, kelimeler)
fn split_words(text: &str) -> (String, Vec<Word>) {
    if !text.contains('<') {
        return (text.trim().to_owned(), Vec::new());
    }
    let mut plain = String::new();
    let mut words: Vec<Word> = Vec::new();
    let mut rest = text;
    while let Some(a) = rest.find('<') {
        let Some(len) = rest[a..].find('>') else { break };
        let before = &rest[..a];
        push_word_text(&mut plain, &mut words, before);
        match stamp(&rest[a + 1..a + len]) {
            Some(ms) => words.push(Word {
                ms,
                ..Word::default()
            }),
            None => push_word_text(&mut plain, &mut words, &rest[a..a + len + 1]),
        }
        rest = &rest[a + len + 1..];
    }
    push_word_text(&mut plain, &mut words, rest);
    // sondaki boş damga son kelimenin bittiği andır
    if let [.., last, stop] = &mut words[..] {
        if stop.text.trim().is_empty() && stop.ms > last.ms {
            last.end = stop.ms;
        }
    }
    words.retain(|w| !w.text.trim().is_empty());
    (plain.trim().to_owned(), words)
}

fn push_word_text(plain: &mut String, words: &mut [Word], s: &str) {
    plain.push_str(s);
    if let Some(w) = words.last_mut() {
        w.text.push_str(s);
    }
}

/// LRC metni → zamana göre sıralı satırlar. Damgasız satırlar atlanır.
pub fn parse_lrc(text: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut shift = 0i64;
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(body) = rest.strip_prefix('[') {
            let Some(end) = body.find(']') else { break };
            let tag = &body[..end];
            if let Some(ms) = stamp(tag) {
                times.push(ms);
            } else if let Some(v) = tag.strip_prefix("offset:") {
                shift = v.trim().parse().unwrap_or(0);
            } else if times.is_empty() && !tag.contains(':') {
                break; // "[Nakarat]" gibi köşeli başlık, etiket değil
            }
            rest = body[end + 1..].trim_start();
        }
        if times.is_empty() {
            continue;
        }
        let (text, words) = split_words(rest);
        for ms in &times {
            out.push(Line {
                ms: *ms,
                text: text.clone(),
                // kelime damgaları mutlak zamandır; satır yinelenirse yalnızca ilk zamana uyar
                words: if times.len() == 1 {
                    words.clone()
                } else {
                    Vec::new()
                },
                end: 0,
            });
        }
    }
    if shift != 0 {
        // LRC kuralı: pozitif offset sözleri öne alır
        for l in &mut out {
            l.ms = (l.ms as i64 - shift).max(0) as u64;
            for w in &mut l.words {
                w.ms = (w.ms as i64 - shift).max(0) as u64;
                w.end = (w.end as i64 - shift).max(0) as u64;
            }
        }
    }
    out.sort_by_key(|l| l.ms);
    out
}

/// Zamansız metin → satırlar (ms = 0)
fn plain_lines(text: &str) -> Vec<Line> {
    text.lines()
        .map(|l| Line {
            text: l.trim().to_owned(),
            ..Line::default()
        })
        .collect()
}

// ---------------------------------------------------------------- lyricsfile

/// Kelimelerin arasındaki boşlukları satırın kendi yazılışından al (bazı kayıtlarda kelimeler boşluksuz)
fn respace(text: &str, words: &mut [Word]) {
    let mut rest = text.trim();
    let mut parts = Vec::with_capacity(words.len());
    for w in words.iter() {
        let mut used = 0;
        let mut it = rest.char_indices().peekable();
        for c in w.text.chars().filter(|c| !c.is_whitespace()) {
            while it.next_if(|x| x.1.is_whitespace()).is_some() {}
            match it.next() {
                Some((i, x)) if x == c => used = i + x.len_utf8(),
                _ => return, // yazılışlar farklı: kelimeler olduğu gibi kalsın
            }
        }
        let tail = rest[used..].len() - rest[used..].trim_start().len();
        parts.push(rest[..used + tail].to_owned());
        rest = &rest[used + tail..];
    }
    if rest.is_empty() {
        for (w, t) in words.iter_mut().zip(parts) {
            w.text = t;
        }
    }
}

/// LRCLIB'in "lyricsfile" alanından kelime kelime zamanlı satırlar; kelime zamanı yoksa None (LRC yeter)
fn word_lines(file: &str) -> Option<Vec<Line>> {
    if !file.contains("words") {
        return None;
    }
    let doc = yaml::parse(file)?;
    let ms = |v: &Value| v.as_f64().filter(|x| (0.0..1e9).contains(x)).map(|x| x as u64);
    let text = |v: &Value| match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        v => Some(v.to_string()),
    };
    let mut out = Vec::new();
    for l in doc["lines"].as_array()? {
        let Some(at) = ms(&l["start_ms"]) else { continue };
        let whole = text(&l["text"]).unwrap_or_default();
        let list = l["words"].as_array().map_or(&[][..], Vec::as_slice);
        let mut words: Vec<Word> = Vec::with_capacity(list.len());
        for w in list {
            let (Some(t), Some(from)) = (text(&w["text"]), ms(&w["start_ms"])) else {
                words.clear();
                break;
            };
            match words.last_mut() {
                Some(prev) if t.trim().is_empty() => prev.text.push_str(&t),
                _ => words.push(Word {
                    ms: from,
                    text: t,
                    end: ms(&w["end_ms"]).filter(|e| *e > from).unwrap_or(0),
                }),
            }
        }
        if words.windows(2).any(|w| w[1].ms < w[0].ms) {
            words.clear(); // sırası bozuk: satır zamanı yeter
        }
        respace(&whole, &mut words);
        if let Some(w) = words.first_mut() {
            w.text = w.text.trim_start().to_owned();
        }
        let joined: String = words.iter().map(|w| w.text.as_str()).collect();
        let line = if words.is_empty() { &whole } else { &joined };
        out.push(Line {
            ms: words.first().map_or(at, |w| at.min(w.ms)),
            text: line.trim().to_owned(),
            words,
            end: ms(&l["end_ms"]).filter(|e| *e > at).unwrap_or(0),
        });
    }
    out.sort_by_key(|l| l.ms);
    out.iter().any(|l| l.words.len() > 1).then_some(out)
}

/// `ms` anında söylenen satır (ilk satırdan önce None)
pub fn current_line(lines: &[Line], ms: i64) -> Option<usize> {
    let n = lines.partition_point(|l| (l.ms as i64) <= ms);
    n.checked_sub(1)
}

/// Son kelime en çok bu kadar uzar (ardı enstrümantalse sonraki satıra kadar sürmesin)
const LAST_WORD: i64 = 2500;

fn next_start(lines: &[Line], i: usize) -> i64 {
    lines
        .get(i + 1)
        .map_or(lines[i].ms as i64 + 5000, |n| n.ms as i64)
}

/// Satırın söylenip bittiği an, ms (kaynakta yoksa tahmini)
pub fn line_end(lines: &[Line], i: usize) -> i64 {
    let Some(l) = lines.get(i) else { return 0 };
    let start = l.ms as i64;
    let next = next_start(lines, i);
    if let Some(w) = l.words.last().filter(|_| l.words.len() > 1) {
        let last = w.ms as i64;
        let stop = match w.end.max(l.end) as i64 {
            e if e > last => e,
            _ => last + LAST_WORD,
        };
        return next.min(stop).max(last + 1);
    }
    // sıradaki satırın başına eşitse gerçek bitiş değil, doldurulmuş değerdir
    let known = l.end as i64;
    if known > start && known < next {
        return known;
    }
    // satır arası uzun boşluklarda (enstrümantal) sona kadar yayma: söyleme hızı ~14 harf/sn kabul
    let chars = l.text.chars().count() as i64;
    let sung = (chars * 1000 / 14).clamp(900, 9000);
    start + (next - start).clamp(1, sung)
}

/// Satırın ne kadarı söylendi, 0..1. Kelime damgası varsa ona göre, yoksa satır süresine yayılarak (tahmini).
pub fn line_progress(lines: &[Line], i: usize, ms: i64) -> f32 {
    let Some(l) = lines.get(i) else { return 0.0 };
    let start = l.ms as i64;
    if ms <= start {
        return 0.0;
    }
    let stop = line_end(lines, i);
    if l.words.len() > 1 {
        let total: usize = l.words.iter().map(|w| w.text.chars().count()).sum();
        let mut done = 0usize;
        for (k, w) in l.words.iter().enumerate() {
            let n = w.text.chars().count();
            let from = w.ms as i64;
            let next = l.words.get(k + 1).map_or(stop, |x| x.ms as i64);
            // kelime bitip ara verildiyse sonraki kelimeye kadar beklenir
            let end = match w.end as i64 {
                e if e > from => next.min(e),
                _ => next,
            }
            .max(from + 1);
            if ms >= end {
                done += n;
                continue;
            }
            let f = ((ms - from).max(0) as f32 / (end - from) as f32).clamp(0.0, 1.0);
            return (done as f32 + f * n as f32) / total.max(1) as f32;
        }
        return 1.0;
    }
    ((ms - start) as f32 / (stop - start) as f32).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------- ad temizleme ve eşleştirme

/// Küçük harf, aksansız, noktalamasız (karşılaştırma için)
pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c {
            'İ' | 'I' | 'ı' | 'î' | 'í' | 'ì' | 'ï' => 'i',
            'Ş' | 'ş' | 'š' => 's',
            'Ğ' | 'ğ' => 'g',
            'Ü' | 'ü' | 'û' | 'ú' | 'ù' => 'u',
            'Ö' | 'ö' | 'ô' | 'ó' | 'ò' | 'õ' => 'o',
            'Ç' | 'ç' | 'ć' | 'č' => 'c',
            'â' | 'á' | 'à' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ñ' => 'n',
            '\'' | '’' | '`' => continue,
            c => c,
        };
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim().to_owned()
}

const JUNK: [&str; 34] = [
    "official",
    "audio",
    "video",
    "lyric",
    "lyrics",
    "visualizer",
    "visualiser",
    "free",
    "download",
    "dl",
    "prod",
    "remaster",
    "remastered",
    "slowed",
    "reverb",
    "sped",
    "speed",
    "nightcore",
    "bass boosted",
    "8d",
    "hd",
    "hq",
    "4k",
    "explicit",
    "clean version",
    "out now",
    "premiere",
    "extended mix",
    "original mix",
    "radio edit",
    "instrumental",
    "tiktok",
    "klip",
    "altyazi",
];

/// Parça adındaki parantezli/köşeli reklam, sürüm ve konuk bilgisini atar
pub fn clean_title(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut group = String::new();
    for c in title.chars() {
        match c {
            '(' | '[' | '{' | '【' => {
                depth += 1;
                if depth == 1 {
                    group.clear();
                    continue;
                }
                group.push(c);
            }
            ')' | ']' | '}' | '】' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let g = norm(&group);
                    let guest = ["ft", "feat", "with"]
                        .iter()
                        .any(|k| g.starts_with(&format!("{k} ")) || g.starts_with(&format!("{k}uring ")));
                    let junk = JUNK.iter().any(|j| {
                        if j.contains(' ') {
                            g.contains(j)
                        } else {
                            g.split(' ').any(|w| w == *j)
                        }
                    });
                    if !junk && !guest && !g.is_empty() {
                        out.push_str(&format!("({})", group.trim()));
                    }
                } else {
                    group.push(c);
                }
            }
            _ if depth > 0 => group.push(c),
            _ => out.push(c),
        }
    }
    if depth > 0 {
        out.push_str(&group); // kapanmamış parantez: metni kaybetme
    }
    // parantezsiz "ft. X" kuyruğu
    let low = out.to_ascii_lowercase(); // bayt konumları aynı kalır
    for k in [" ft. ", " ft ", " feat. ", " feat ", " prod. ", " prod by "] {
        if let Some(i) = low.find(k) {
            if i > 0 && out.is_char_boundary(i) {
                out.truncate(i);
                break;
            }
        }
    }
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c == '-' || c == '|' || c == '~' || c.is_whitespace())
        .to_owned()
}

/// Kelime örtüşmesi, 0..1 (sıradan bağımsız, kısa olanın kapsanmasını da ödüllendirir)
pub fn similarity(a: &str, b: &str) -> f32 {
    let (a, b) = (norm(a), norm(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let ta: Vec<&str> = a.split(' ').collect();
    let mut tb: Vec<&str> = b.split(' ').collect();
    let (na, nb) = (ta.len() as f32, tb.len() as f32);
    let mut common = 0.0;
    for w in &ta {
        if let Some(i) = tb.iter().position(|x| x == w) {
            tb.swap_remove(i);
            common += 1.0;
        }
    }
    let dice = 2.0 * common / (na + nb);
    let cover = common / na.min(nb);
    dice * 0.7 + cover * 0.3
}

/// Başlık hız değiştirilmiş bir sürümü mü anlatıyor
pub fn is_retimed(title: &str) -> bool {
    let t = norm(title);
    ["slowed", "sped up", "speed up", "spedup", "nightcore", "daycore"]
        .iter()
        .any(|k| t.contains(k))
}

/// Hızı değiştirilmiş sürümlerde söz zamanlarının çarpanı; makul değilse 1
pub fn guess_scale(title: &str, track_s: f64, lyric_s: f64) -> f32 {
    if !is_retimed(title) || lyric_s < 30.0 || track_s < 30.0 {
        return 1.0;
    }
    let r = track_s / lyric_s;
    if (0.6..=1.7).contains(&r) {
        r as f32
    } else {
        1.0
    }
}

fn score(want_artist: &str, want_title: &str, track_s: f64, retimed: bool, l: &Lyrics) -> f32 {
    let t = similarity(want_title, &clean_title(&l.track));
    let a = similarity(want_artist, &l.artist);
    let d = if track_s <= 0.0 || l.duration <= 0.0 || retimed {
        0.6
    } else {
        let diff = (track_s - l.duration).abs();
        (1.0 - (diff as f32 - 2.0).max(0.0) / 18.0).clamp(0.0, 1.0)
    };
    // başlık tutmuyorsa sanatçı ve süre kurtarmasın
    if t < 0.45 {
        return 0.0;
    }
    let words = if l.word_timed() { 0.02 } else { 0.0 };
    t * 0.5 + a * 0.28 + d * 0.22 + words + if l.synced { 0.03 } else { 0.0 }
}

// ---------------------------------------------------------------- LRCLIB

fn from_api(v: &Value) -> Option<Lyrics> {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
    let instrumental = v["instrumental"].as_bool().unwrap_or(false);
    let synced = v["lyricsfile"]
        .as_str()
        .and_then(word_lines)
        .unwrap_or_else(|| parse_lrc(v["syncedLyrics"].as_str().unwrap_or("")));
    let plain = s("plainLyrics");
    let (lines, is_synced) = if !synced.is_empty() {
        (synced, true)
    } else {
        (plain_lines(&plain), false)
    };
    if !instrumental && lines.iter().all(|l| l.text.is_empty()) {
        return None;
    }
    Some(Lyrics {
        id: v["id"].as_u64().unwrap_or(0),
        track: v["trackName"]
            .as_str()
            .or(v["name"].as_str())
            .unwrap_or("")
            .to_owned(),
        artist: s("artistName"),
        duration: v["duration"].as_f64().unwrap_or(0.0),
        synced: is_synced,
        instrumental,
        lines,
    })
}

/// Elle arama (söz penceresindeki "Sözleri ara…")
pub fn search(sc: &Sc, q: &str) -> Res<Vec<Lyrics>> {
    let v = sc.get_json(&format!("{API}/search"), &[("q", q)])?;
    Ok(list_of(v.as_ref()))
}

fn list_of(v: Option<&Value>) -> Vec<Lyrics> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(from_api).collect())
        .unwrap_or_default()
}

/// Parça için en iyi eşleşme; bulunamazsa None
fn find(sc: &Sc, t: &Track) -> Res<Option<Lyrics>> {
    let (artist, title) = t.scrobble_names();
    let clean = clean_title(&title);
    let title = if clean.is_empty() { title } else { clean };
    let track_s = t.duration_ms() as f64 / 1000.0;
    let retimed = is_retimed(t.title());
    let mut pool: Vec<Lyrics> = Vec::new();
    // 1) tam eşleşme (404 = yok)
    if !retimed && (1.0..=3600.0).contains(&track_s) {
        let dur = (track_s.round() as u64).to_string();
        let params = [
            ("artist_name", artist.as_str()),
            ("track_name", title.as_str()),
            ("duration", dur.as_str()),
        ];
        // burada hata olursa vazgeçme: aşağıdaki arama yine bulabilir (ağ yoksa o da hata verir)
        let exact = sc.get_json(&format!("{API}/get"), &params).ok().flatten();
        if let Some(l) = exact.as_ref().and_then(from_api) {
            if l.synced || l.instrumental {
                return Ok(Some(l));
            }
            pool.push(l);
        }
    }
    // 2) arama: önce sanatçı + ad, sonra yalnızca ad
    let both = format!("{artist} {title}");
    for q in [both.as_str(), title.as_str()] {
        let v = sc.get_json(&format!("{API}/search"), &[("q", q)])?;
        pool.extend(list_of(v.as_ref()));
        if pool
            .iter()
            .any(|l| l.synced && score(&artist, &title, track_s, retimed, l) > 0.85)
        {
            break;
        }
    }
    let best = pool
        .into_iter()
        .map(|l| (score(&artist, &title, track_s, retimed, &l), l))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    Ok(best.filter(|(s, _)| *s >= MIN_SCORE).map(|(_, l)| l))
}

/// Satır zamanlı sözlerin kelime kelime zamanlanmışını ara: önce aynı kayıtta (sonradan zamanlanmış olabilir), sonra
/// aynı şarkının başka kaydında. Bulunamasa da dönen kayıtta "bakıldı" yazar; diske arayüz yazar.
pub fn find_words(sc: &Sc, s: &Stored, now: i64) -> Res<Stored> {
    let mut s = s.clone();
    let Some(have) = &s.lyrics else { return Ok(s) };
    let same = sc.get_json(&format!("{API}/get/{}", have.id), &[])?;
    let mut best = same.as_ref().and_then(from_api).filter(Lyrics::word_timed);
    // elle kaydırılmış sözün zamanı başka kayıtta tutmaz
    if best.is_none() && s.offset_ms == 0 {
        let names = [
            ("track_name", have.track.as_str()),
            ("artist_name", have.artist.as_str()),
        ];
        let v = sc.get_json(&format!("{API}/search"), &names)?;
        let apart = |l: &Lyrics| (l.duration - have.duration).abs();
        best = list_of(v.as_ref())
            .into_iter()
            .filter(|l| l.word_timed() && apart(l) <= 2.0)
            .filter(|l| similarity(&l.track, &have.track) > 0.85 && similarity(&l.artist, &have.artist) > 0.6)
            .min_by(|a, b| apart(a).total_cmp(&apart(b)));
    }
    if best.is_some() {
        s.lyrics = best;
    }
    s.words_at = now;
    Ok(s)
}

/// Düz metin ya da LRC'den sözler
fn from_text(t: &Track, text: &str) -> Lyrics {
    let timed = parse_lrc(text);
    let synced = !timed.is_empty();
    Lyrics {
        track: t.title().to_owned(),
        artist: t.artist().to_owned(),
        duration: t.duration_ms() as f64 / 1000.0,
        synced,
        lines: if synced { timed } else { plain_lines(text) },
        ..Lyrics::default()
    }
}

/// Bilgisayardaki dosyada önce kendi sözleri (yanındaki .lrc ya da gömülü), sonra disk, sonra LRCLIB.
/// Ağ hatasında kayıt yazılmaz (sonra yeniden denensin).
pub fn load(sc: &Sc, t: &Track, now: i64) -> Res<Stored> {
    if let Some(l) = crate::files::lyrics(t).map(|text| from_text(t, &text)) {
        // elle yapılmış kaydırma dursun
        let same = |s: &Stored| s.lyrics.as_ref().is_some_and(|x| x.lines == l.lines);
        if let Some(s) = read(t.id).filter(same) {
            return Ok(s);
        }
        let s = stored_for(t, Some(l), now);
        write(t.id, &s);
        return Ok(s);
    }
    if let Some(s) = read(t.id) {
        if s.lyrics.is_some() || now - s.at < RETRY_AFTER {
            return Ok(s);
        }
    }
    let lyrics = find(sc, t)?;
    let s = stored_for(t, lyrics, now);
    write(t.id, &s);
    Ok(s)
}

/// Seçilen sözler için kayıt (ölçek tahminiyle)
pub fn stored_for(t: &Track, lyrics: Option<Lyrics>, now: i64) -> Stored {
    let scale = lyrics.as_ref().map_or(1.0, |l| {
        guess_scale(t.title(), t.duration_ms() as f64 / 1000.0, l.duration)
    });
    Stored {
        lyrics,
        scale,
        at: now,
        ..Stored::default()
    }
}

fn path(id: u64) -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("lyrics").join(format!("{id}.json")))
}

fn read(id: u64) -> Option<Stored> {
    let text = std::fs::read_to_string(path(id)?).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn write(id: u64, s: &Stored) {
    let Some(p) = path(id) else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(body) = serde_json::to_string(s) {
        let _ = std::fs::write(p, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc_basic_multi_and_offset() {
        let l = parse_lrc(
            "[ar:Biri]\n[ti:Ad]\n[00:12.50]ilk satır\n[00:05]erken\n[01:02.345][00:20.1]nakarat\n\ndamgasız\n[00:30.00]",
        );
        let got: Vec<(u64, &str)> = l.iter().map(|x| (x.ms, x.text.as_str())).collect();
        assert_eq!(
            got,
            vec![
                (5000, "erken"),
                (12_500, "ilk satır"),
                (20_100, "nakarat"),
                (30_000, ""),
                (62_345, "nakarat")
            ]
        );
        // pozitif offset sözleri öne alır
        assert_eq!(parse_lrc("[offset:500]\n[00:10.00]a")[0].ms, 9500);
        assert_eq!(parse_lrc("[offset:-500]\n[00:10.00]a")[0].ms, 10_500);
        assert!(parse_lrc("düz metin\n[Nakarat]\nsözler").is_empty());
    }

    #[test]
    fn lrc_word_stamps() {
        let l = parse_lrc("[00:10.00]<00:10.00>Bir <00:10.50>iki <00:11.00>üç\n[00:12.00]son");
        assert_eq!(l[0].text, "Bir iki üç");
        assert_eq!(l[0].words.len(), 3);
        assert_eq!(l[0].words[1].ms, 10_500);
        // "Bir " bitti, "iki " yarısında: (4 + 2) / 10
        let p = line_progress(&l, 0, 10_750);
        assert!((p - 0.6).abs() < 0.02, "{p}");
        assert_eq!(line_progress(&l, 0, 9000), 0.0);
        assert_eq!(line_progress(&l, 0, 12_500), 1.0);
        // sondaki damga son kelimenin bittiği an
        let l = parse_lrc("[00:10.00]<00:10.00>Bir <00:10.50>iki <00:11.00>");
        assert_eq!((l[0].words.len(), l[0].words[1].end), (2, 11_000));
        assert_eq!(line_end(&l, 0), 11_000);
    }

    const WORDY: &str = "version: '1.0'\nmetadata:\n  title: Ad\n  artist: Biri\nlines:\n  - text: 'Bir iki, üç'\n    start_ms: \
                         10000\n    end_ms: 14000\n    words:\n      - text: 'Bir '\n        start_ms: 10000\n        end_ms: \
                         10400\n      - text: 'iki, '\n        start_ms: 11000\n        end_ms: 11500\n      - text: üç\n        \
                         start_ms: 12000\n        end_ms: 13000\n  - text: satırdan ibaret\n    start_ms: 15000\n    end_ms: \
                         17000\n  - text: yan yana\n    start_ms: 20000\n    words:\n      - text: yan\n        start_ms: \
                         20000\n      - text: yana\n        start_ms: 20500\nplain: |\n  Bir iki, üç\n";

    #[test]
    fn lyricsfile_words_drive_the_sweep() {
        let l = word_lines(WORDY).unwrap();
        assert_eq!(
            (l.len(), l[0].text.as_str(), l[0].end),
            (3, "Bir iki, üç", 14_000)
        );
        assert_eq!((l[0].words[1].ms, l[0].words[1].end), (11_000, 11_500));
        // "Bir " bitti, "iki, " henüz başlamadı: araya giren sessizlikte bekler
        let quarter = 4.0 / 11.0;
        for ms in [10_400, 10_700, 10_999] {
            assert!((line_progress(&l, 0, ms) - quarter).abs() < 0.01, "{ms}");
        }
        assert!((line_progress(&l, 0, 11_250) - 6.5 / 11.0).abs() < 0.01);
        assert_eq!(line_progress(&l, 0, 13_000), 1.0);
        // kelimesiz satır verilen anda biter
        assert_eq!(line_end(&l, 1), 17_000);
        // boşluksuz yazılmış kelimeler satırın yazılışına oturur
        assert_eq!(l[2].text, "yan yana");
        assert_eq!(l[2].words[0].text, "yan ");
    }

    #[test]
    fn lyricsfile_without_usable_words_falls_back() {
        assert!(word_lines("version: '1.0'\nlines:\n  - text: a\n    start_ms: 1\nplain: words\n").is_none());
        assert!(word_lines("words: [").is_none());
        // sırası bozuk kelimeler atılır
        let back = "lines:\n  - {text: a b, start_ms: 5, words: [{text: 'a ', start_ms: 9}, {text: b, start_ms: 6}]}\n";
        assert!(word_lines(back).is_none());
        let v: Value = serde_json::from_str(&format!(
            r#"{{"id":3,"trackName":"Ad","artistName":"Biri","duration":60.0,"syncedLyrics":"[00:01.00]x","lyricsfile":{}}}"#,
            serde_json::to_string(WORDY).unwrap()
        ))
        .unwrap();
        let l = from_api(&v).unwrap();
        assert!(l.synced && l.word_timed() && l.lines.len() == 3);
        let mut s = Stored {
            lyrics: Some(l),
            ..Stored::default()
        };
        assert!(!s.wants_words(1_000_000_000));
        s.lyrics.as_mut().unwrap().lines = parse_lrc("[00:01.00]x");
        assert!(s.wants_words(1_000_000_000));
        s.words_at = 999_999_000;
        assert!(!s.wants_words(1_000_000_000));
    }

    #[test]
    fn line_lookup_and_estimated_sweep() {
        let l = parse_lrc("[00:01.00]merhaba dünya\n[00:03.00]ikinci\n[00:40.00]üçüncü");
        assert_eq!(current_line(&l, 500), None);
        assert_eq!(current_line(&l, 1000), Some(0));
        assert_eq!(current_line(&l, 39_999), Some(1));
        assert_eq!(current_line(&l, 99_999), Some(2));
        // 37 sn'lik boşluğa yayılmaz, söyleme süresinde biter
        assert_eq!(line_progress(&l, 1, 4500), 1.0);
        assert!(line_progress(&l, 0, 1400) > 0.2);
    }

    #[test]
    fn titles_are_cleaned() {
        assert_eq!(clean_title("Neon Rain (slowed + reverb)"), "Neon Rain");
        assert_eq!(clean_title("Kuzu Kuzu [Official Video] (HD)"), "Kuzu Kuzu");
        assert_eq!(clean_title("Song (feat. Someone) (Remix)"), "Song (Remix)");
        assert_eq!(clean_title("Ad ft. Konuk"), "Ad");
        assert_eq!(clean_title("Aşk (Bitti"), "Aşk Bitti");
        // "deli" içindeki "dl" gibi parçalar çöp sayılmaz
        assert_eq!(clean_title("Şarkı (Deliler)"), "Şarkı (Deliler)");
    }

    #[test]
    fn matching_prefers_right_song() {
        let mk = |track: &str, artist: &str, d: f64| Lyrics {
            track: track.into(),
            artist: artist.into(),
            duration: d,
            synced: true,
            lines: parse_lrc("[00:01.00]a"),
            ..Default::default()
        };
        let ok = score(
            "Tarkan",
            "Kuzu Kuzu",
            230.0,
            false,
            &mk("Kuzu Kuzu", "Tarkan", 231.0),
        );
        let live = score(
            "Tarkan",
            "Kuzu Kuzu",
            230.0,
            false,
            &mk("Kuzu Kuzu", "Tarkan", 320.0),
        );
        let other = score(
            "Tarkan",
            "Kuzu Kuzu",
            230.0,
            false,
            &mk("Şımarık", "Tarkan", 230.0),
        );
        assert!(ok > 0.95 && live < ok && other == 0.0);
        assert!(similarity("Şıkıdım", "sikidim") == 1.0);
        assert!(similarity("bambaşka", "kuzu") == 0.0);
    }

    #[test]
    fn retimed_versions_scale() {
        // 200 sn'lik şarkının 250 sn'lik slowed sürümü: sözler 1,25 kat uzar
        let s = Stored {
            scale: guess_scale("Ad (slowed + reverb)", 250.0, 200.0),
            ..Default::default()
        };
        assert!((s.scale - 1.25).abs() < 1e-6);
        assert_eq!(s.lyric_ms(12_500), 10_000);
        assert_eq!(s.track_ms(10_000), 12_500);
        assert_eq!(guess_scale("Ad", 250.0, 200.0), 1.0);
        assert_eq!(guess_scale("Ad slowed", 900.0, 200.0), 1.0);
        let late = Stored {
            offset_ms: -300,
            ..Default::default()
        };
        assert_eq!(late.lyric_ms(1000), 700);
        assert_eq!(late.track_ms(700), 1000);
    }

    #[test]
    fn api_shape() {
        let v: Value = serde_json::from_str(
            r#"{"id":7,"trackName":"A","artistName":"B","duration":12.0,"instrumental":false,"plainLyrics":"x\ny","syncedLyrics":null}"#,
        )
        .unwrap();
        let l = from_api(&v).unwrap();
        assert!(!l.synced && l.lines.len() == 2);
        let none: Value = serde_json::from_str(r#"{"id":7,"plainLyrics":null}"#).unwrap();
        assert!(from_api(&none).is_none());
    }
}
