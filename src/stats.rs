//! Rust, stats.rs, dinleme istatistikleri — her dinleme plays.jsonl dosyasına bir satır olarak eklenir
//! (yalnızca bu bilgisayarda). Özet: toplam süre, en çok dinlenen sanatçı/parçalar, saatlere ve günlere dağılım.

use crate::util::civil;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

/// Bir dinleme (30 sn'den kısa dinlemeler kaydedilmez)
#[derive(Clone, Serialize, Deserialize)]
pub struct Play {
    /// başlangıç, unix sn
    pub ts: i64,
    pub id: u64,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub artist_id: Option<u64>,
    #[serde(default)]
    pub art: Option<String>,
    /// gerçekten dinlenen süre
    pub ms: u64,
}

pub const MIN_MS: u64 = 30_000;

fn path() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("plays.jsonl"))
}

pub fn append(p: &Play) {
    let Some(path) = path() else { return };
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let Ok(line) = serde_json::to_string(p) else {
        return;
    };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

pub fn load() -> Vec<Play> {
    let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

pub fn clear() {
    if let Some(p) = path() {
        let _ = std::fs::remove_file(p);
    }
}

/// Bir şarkı kaç kez, en son ne zaman dinlendi
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    pub plays: u32,
    pub last: i64,
}

pub fn heard(plays: &[Play]) -> HashMap<u64, Heard> {
    let mut m: HashMap<u64, Heard> = HashMap::new();
    for p in plays {
        let h = m.entry(p.id).or_default();
        h.plays += 1;
        h.last = h.last.max(p.ts);
    }
    m
}

pub struct ArtistStat {
    pub name: String,
    pub id: Option<u64>,
    pub art: Option<String>,
    pub ms: u64,
    pub plays: u32,
}

pub struct TrackStat {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub ms: u64,
    pub plays: u32,
}

pub struct Summary {
    pub total_ms: u64,
    pub plays: u32,
    pub artists: Vec<ArtistStat>,
    pub tracks: Vec<TrackStat>,
    /// yerel saate göre 0..23
    pub hours: [u64; 24],
    /// son `days` günün dakikaları, eskiden yeniye
    pub days: Vec<u64>,
    /// son bir yılın her gününün dakikaları (dönemden bağımsız), eskiden yeniye; pazartesiyle başlar, bugünle biter
    pub year: Vec<u64>,
}

/// Takvimde gösterilen hafta sayısı
pub const WEEKS: i64 = 53;

/// Günlere göre dakikalar: 53 hafta öncesinin pazartesisinden bugüne
fn calendar(plays: &[Play], today: i64, tz: i64) -> Vec<u64> {
    // 1970-01-01 perşembeydi: pazartesiden bugüne geçen gün
    let into_week = (today + 3).rem_euclid(7);
    let first = today - into_week - (WEEKS - 1) * 7;
    let mut ms = vec![0u64; (today - first + 1) as usize];
    for p in plays {
        let day = (p.ts + tz).div_euclid(86_400) - first;
        if let Some(d) = usize::try_from(day).ok().and_then(|d| ms.get_mut(d)) {
            *d += p.ms;
        }
    }
    ms.into_iter().map(|v| v / 60_000).collect()
}

/// `since`: bu andan sonraki dinlemeler (unix sn); `tz`: yerel saat farkı (sn); `days`: gün grafiği uzunluğu
pub fn summarize(plays: &[Play], since: i64, now: i64, tz: i64, days: usize) -> Summary {
    let mut artists: HashMap<String, ArtistStat> = HashMap::new();
    let mut tracks: HashMap<u64, TrackStat> = HashMap::new();
    let mut hours = [0u64; 24];
    let mut day_ms = vec![0u64; days];
    let today = (now + tz).div_euclid(86_400);
    let (mut total_ms, mut count) = (0u64, 0u32);
    for p in plays.iter().filter(|p| p.ts >= since && p.ts <= now) {
        total_ms += p.ms;
        count += 1;
        let local = p.ts + tz;
        hours[(local.rem_euclid(86_400) / 3600) as usize] += p.ms;
        let back = today - local.div_euclid(86_400);
        if back >= 0 && (back as usize) < days {
            day_ms[days - 1 - back as usize] += p.ms;
        }
        let a = artists
            .entry(p.artist.to_lowercase())
            .or_insert_with(|| ArtistStat {
                name: p.artist.clone(),
                id: p.artist_id,
                art: p.art.clone(),
                ms: 0,
                plays: 0,
            });
        a.ms += p.ms;
        a.plays += 1;
        let t = tracks.entry(p.id).or_insert_with(|| TrackStat {
            id: p.id,
            title: p.title.clone(),
            artist: p.artist.clone(),
            art: p.art.clone(),
            ms: 0,
            plays: 0,
        });
        t.ms += p.ms;
        t.plays += 1;
    }
    let mut artists: Vec<ArtistStat> = artists.into_values().collect();
    artists.sort_by(|a, b| b.ms.cmp(&a.ms));
    let mut tracks: Vec<TrackStat> = tracks.into_values().collect();
    tracks.sort_by(|a, b| b.plays.cmp(&a.plays).then(b.ms.cmp(&a.ms)));
    Summary {
        total_ms,
        plays: count,
        artists,
        tracks,
        hours,
        days: day_ms.into_iter().map(|ms| ms / 60_000).collect(),
        year: calendar(plays, today, tz),
    }
}

/// Bir takvim yılının özeti ("2026 özetin"); yalnızca RustCloud'un kaydettiği dinlemelerden
pub struct Recap {
    pub year: i64,
    pub sum: Summary,
    /// aylara göre dakika
    pub months: [u64; 12],
    /// en çok dinlenen gün: (ay, gün, dakika)
    pub best_day: (u32, u32, u64),
    /// üst üste dinlenen en uzun gün serisi
    pub streak: u32,
    pub active_days: u32,
    /// yılın ilk kaydı: (ay, gün, parça, sanatçı)
    pub first: (u32, u32, String, String),
}

/// Günün hangi vaktinde dinliyor
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clock {
    Night,
    Morning,
    Day,
    Evening,
}

impl Recap {
    pub fn minutes(&self) -> u64 {
        self.sum.total_ms / 60_000
    }

    pub fn clock(&self) -> Clock {
        let of = |r: std::ops::Range<usize>| self.sum.hours[r].iter().sum::<u64>();
        // aralıklar eşit uzunlukta değil: saat başına ortalama
        [
            (Clock::Night, of(0..5) / 5),
            (Clock::Morning, of(5..12) / 7),
            (Clock::Day, of(12..18) / 6),
            (Clock::Evening, of(18..24) / 6),
        ]
        .into_iter()
        .max_by_key(|x| x.1)
        .map_or(Clock::Day, |x| x.0)
    }
}

fn day_of(ts: i64, tz: i64) -> i64 {
    (ts + tz).div_euclid(86_400)
}

/// Kaydı olan yıllar, yenisi başta
pub fn years(plays: &[Play], tz: i64) -> Vec<i64> {
    let mut v: Vec<i64> = plays.iter().map(|p| civil(day_of(p.ts, tz)).0).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v
}

pub fn recap(plays: &[Play], year: i64, tz: i64) -> Option<Recap> {
    let mut of_year: Vec<Play> = plays
        .iter()
        .filter(|p| civil(day_of(p.ts, tz)).0 == year)
        .cloned()
        .collect();
    of_year.sort_by_key(|p| p.ts);
    let (first, last) = (of_year.first()?, of_year.last()?);
    let mut months = [0u64; 12];
    let mut days: std::collections::BTreeMap<i64, u64> = Default::default();
    for p in &of_year {
        let day = day_of(p.ts, tz);
        months[civil(day).1 as usize - 1] += p.ms;
        *days.entry(day).or_default() += p.ms;
    }
    let (mut streak, mut run, mut before) = (0u32, 0u32, None);
    for day in days.keys() {
        run = if before == Some(day - 1) { run + 1 } else { 1 };
        streak = streak.max(run);
        before = Some(*day);
    }
    let best = days
        .iter()
        .max_by_key(|(_, ms)| **ms)
        .map_or((0, 0), |(d, ms)| (*d, *ms));
    let (_, bm, bd) = civil(best.0);
    let (_, fm, fd) = civil(day_of(first.ts, tz));
    Some(Recap {
        year,
        sum: summarize(&of_year, first.ts, last.ts, tz, 1),
        months: months.map(|ms| ms / 60_000),
        best_day: (bm, bd, best.1 / 60_000),
        streak,
        active_days: days.len() as u32,
        first: (fm, fd, first.title.clone(), first.artist.clone()),
    })
}

/// Duvardaki saat: yerel saatle unix saniyesi, kesirli
pub fn local_now() -> f64 {
    let d = SystemTime::now().duration_since(UNIX_EPOCH);
    d.map_or(0.0, |d| d.as_secs_f64()) + local_offset() as f64
}

/// Yerel saat dilimi farkı (sn, yaz saati dahil)
pub fn local_offset() -> i64 {
    static ONCE: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *ONCE.get_or_init(read_offset)
}

fn read_offset() -> i64 {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut tz: TIME_ZONE_INFORMATION = std::mem::zeroed();
        let r = GetTimeZoneInformation(&mut tz);
        // 2 = TIME_ZONE_ID_DAYLIGHT
        let bias = tz.Bias + if r == 2 { tz.DaylightBias } else { tz.StandardBias };
        -(bias as i64) * 60
    }
    #[cfg(not(windows))]
    {
        // "+0300" biçiminde
        std::process::Command::new("date")
            .arg("+%z")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| {
                let s = s.trim();
                let sign = if s.starts_with('-') { -1 } else { 1 };
                let d = s.trim_start_matches(['+', '-']);
                let h: i64 = d.get(0..2)?.parse().ok()?;
                let m: i64 = d.get(2..4)?.parse().ok()?;
                Some(sign * (h * 3600 + m * 60))
            })
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(ts: i64, id: u64, artist: &str, ms: u64) -> Play {
        Play {
            ts,
            id,
            title: format!("t{id}"),
            artist: artist.into(),
            artist_id: None,
            art: None,
            ms,
        }
    }

    #[test]
    fn summary_counts_and_orders() {
        let now = 1_000_000;
        let plays = vec![
            play(now - 100, 1, "A", 60_000),
            play(now - 200, 1, "A", 60_000),
            play(now - 300, 2, "B", 180_000),
            play(now - 90_000, 3, "C", 60_000),  // dünden
            play(now - 900_000, 4, "D", 60_000), // aralık dışı
        ];
        let s = summarize(&plays, now - 100_000, now, 0, 7);
        assert_eq!(s.plays, 4);
        assert_eq!(s.total_ms, 360_000);
        assert_eq!(s.artists[0].name, "B");
        assert_eq!(s.tracks[0].id, 1);
        assert_eq!(s.days.len(), 7);
        assert_eq!(s.days.iter().sum::<u64>(), 6);
        assert_eq!(s.hours.iter().sum::<u64>(), 360_000);
    }

    #[test]
    fn calendar() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(-1), (1969, 12, 31));
        for iso in ["2026-12-31", "2024-02-29", "2027-01-01", "2000-03-01"] {
            let ts = crate::util::iso_to_unix(&format!("{iso}T00:00:00Z")).unwrap();
            let (y, m, d) = civil(ts / 86_400);
            assert_eq!(format!("{y:04}-{m:02}-{d:02}"), iso);
        }
    }

    #[test]
    fn year_recap() {
        let at = |iso: &str| crate::util::iso_to_unix(iso).unwrap();
        let tz = 3 * 3600;
        let plays = vec![
            play(at("2026-12-08T10:00:00Z"), 1, "A", 600_000),
            play(at("2026-12-09T10:00:00Z"), 2, "B", 1_200_000),
            play(at("2026-12-10T10:00:00Z"), 1, "A", 600_000),
            play(at("2026-12-20T21:30:00Z"), 1, "A", 3_600_000), // yerel saatle 21 Aralık 00:30
            // UTC'de 2025, yerel saatle 1 Ocak 2026
            play(at("2025-12-31T22:00:00Z"), 3, "C", 60_000),
            // yerel saatle 2027
            play(at("2026-12-31T21:30:00Z"), 9, "Z", 60_000),
        ];
        assert_eq!(years(&plays, tz), [2027, 2026]);
        let r = recap(&plays, 2026, tz).unwrap();
        assert_eq!(r.sum.plays, 5);
        assert_eq!(r.minutes(), 101);
        assert_eq!((r.months[0], r.months[11]), (1, 100));
        assert_eq!(r.best_day, (12, 21, 60));
        assert_eq!((r.streak, r.active_days), (3, 5));
        assert_eq!((r.first.0, r.first.1, r.first.3.as_str()), (1, 1, "C"));
        assert_eq!(r.sum.artists[0].name, "A");
        assert_eq!(r.clock(), Clock::Night);
        assert!(recap(&plays, 2024, tz).is_none());
    }
}
