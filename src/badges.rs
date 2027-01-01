//! Rust, badges.rs, rozetler — dinleme kaydından (stats.rs) hesaplanır. Her rozetin beş kademesi var; ne zaman kazanıldığı da
//! kayıttan bulunur, bu yüzden eski dinlemeler de sayılır. Kutlananlar badges.json'da.

use crate::stats::Play;
use crate::util::civil;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const LEVELS: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum Kind {
    /// toplam süre
    Hours,
    /// üst üste günler
    Streak,
    Artists,
    Songs,
    /// aynı şarkı bir günde
    Loop,
    /// gece yarısından 5'e
    Night,
    /// 5'ten 8'e
    Dawn,
    /// bir günde en uzun
    Marathon,
    /// bir sanatçıyla geçen süre
    Fan,
    /// yılbaşı gece yarısını müzikle karşılama
    NewYear,
    Quiz,
    Line,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Hours,
        Kind::Streak,
        Kind::Artists,
        Kind::Songs,
        Kind::Loop,
        Kind::Night,
        Kind::Dawn,
        Kind::Marathon,
        Kind::Fan,
        Kind::NewYear,
        Kind::Quiz,
        Kind::Line,
    ];

    /// Kademeler; süreler dakika
    pub fn steps(self) -> [u64; LEVELS] {
        match self {
            Kind::Hours => [60, 600, 3_000, 6_000, 30_000],
            Kind::Streak => [3, 7, 30, 100, 365],
            Kind::Artists => [10, 50, 100, 250, 500],
            Kind::Songs => [25, 100, 300, 1_000, 3_000],
            Kind::Loop => [3, 5, 10, 20, 40],
            Kind::Night => [60, 300, 1_200, 3_000, 6_000],
            Kind::Dawn => [1, 5, 20, 50, 100],
            Kind::Marathon => [120, 240, 360, 480, 720],
            Kind::Fan => [60, 300, 600, 1_500, 3_000],
            Kind::NewYear => [1, 2, 3, 5, 10],
            Kind::Quiz => [200, 400, 600, 800, 950],
            Kind::Line => [200, 400, 600, 800, 950],
        }
    }

    /// Ölçüsü süre mi (dakika)
    pub fn is_time(self) -> bool {
        matches!(self, Kind::Hours | Kind::Night | Kind::Marathon | Kind::Fan)
    }
}

#[derive(Clone, Debug)]
pub struct Badge {
    pub kind: Kind,
    /// şimdiye kadarki sayı ya da dakika
    pub have: u64,
    /// kazanılan kademe, 0..=5
    pub level: usize,
    /// son kademenin kazanıldığı gün (1970'ten beri); bilmecelerde bilinmez
    pub when: Option<i64>,
    /// kiminle ya da hangi şarkıyla
    pub who: String,
}

impl Badge {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            have: 0,
            level: 0,
            when: None,
            who: String::new(),
        }
    }

    /// Ölçü yükseldi; kademe atladıysa gününü yaz
    fn reach(&mut self, v: u64, day: Option<i64>, who: &str) {
        if v <= self.have {
            return;
        }
        self.have = v;
        if self.who != who {
            self.who = who.to_owned();
        }
        let level = self.kind.steps().iter().filter(|s| v >= **s).count();
        if level > self.level {
            self.level = level;
            self.when = day;
        }
    }

    /// Sıradaki kademenin sınırı
    pub fn next(&self) -> Option<u64> {
        self.kind.steps().get(self.level).copied()
    }

    /// Sıradaki kademeye ne kadar yakın, 0..1
    pub fn progress(&self) -> f32 {
        self.next()
            .map_or(1.0, |n| (self.have as f32 / n as f32).clamp(0.0, 1.0))
    }
}

/// Dinleme, yılbaşı gece yarısının iki yanındaki yarım saate değiyor mu → karşılanan yıl
fn new_year_of(start: i64, ms: u64) -> Option<i64> {
    let end = start + ms as i64 / 1000;
    // dinleme en çok iki güne yayılır: gece yarısı ikisinden birinin başıdır
    (start.div_euclid(86_400)..=end.div_euclid(86_400) + 1).find_map(|day| {
        let (y, m, d) = civil(day);
        let midnight = day * 86_400;
        ((m, d) == (1, 1) && start < midnight + 1800 && end > midnight - 1800).then_some(y)
    })
}

/// `quiz`, `line`: bilmecelerin en yüksek puanları
pub fn compute(plays: &[Play], tz: i64, quiz: u64, line: u64) -> Vec<Badge> {
    let mut list: Vec<&Play> = plays.iter().collect();
    list.sort_by_key(|p| p.ts);
    let mut b: BTreeMap<Kind, Badge> = Kind::ALL.iter().map(|k| (*k, Badge::new(*k))).collect();
    let mut up = |k: Kind, v: u64, day: Option<i64>, who: &str| {
        if let Some(x) = b.get_mut(&k) {
            x.reach(v, day, who);
        }
    };
    let (mut total, mut night) = (0u64, 0u64);
    let mut artists: HashMap<String, u64> = HashMap::new();
    let mut songs: HashSet<u64> = HashSet::new();
    let (mut dawns, mut years) = (BTreeSet::new(), BTreeSet::new());
    // günün sayaçları
    let mut today = i64::MIN;
    let (mut run, mut day_ms) = (0u64, 0u64);
    let mut loops: HashMap<u64, u64> = HashMap::new();
    for p in list {
        let local = p.ts + tz;
        let day = local.div_euclid(86_400);
        let at = Some(day);
        if day != today {
            run = if day == today.saturating_add(1) {
                run + 1
            } else {
                1
            };
            (today, day_ms) = (day, 0);
            loops.clear();
        }
        total += p.ms;
        day_ms += p.ms;
        up(Kind::Hours, total / 60_000, at, "");
        up(Kind::Streak, run, at, "");
        up(Kind::Marathon, day_ms / 60_000, at, "");
        let n = loops.entry(p.id).or_default();
        *n += 1;
        up(Kind::Loop, *n, at, &p.title);
        songs.insert(p.id);
        up(Kind::Songs, songs.len() as u64, at, "");
        let ms = artists.entry(p.artist.to_lowercase()).or_default();
        *ms += p.ms;
        up(Kind::Fan, *ms / 60_000, at, &p.artist);
        up(Kind::Artists, artists.len() as u64, at, "");
        let hour = local.rem_euclid(86_400) / 3600;
        if hour < 5 {
            night += p.ms;
            up(Kind::Night, night / 60_000, at, "");
        } else if hour < 8 {
            dawns.insert(day);
            up(Kind::Dawn, dawns.len() as u64, at, "");
        }
        if let Some(y) = new_year_of(local, p.ms) {
            years.insert(y);
            up(Kind::NewYear, years.len() as u64, at, "");
        }
    }
    up(Kind::Quiz, quiz, None, "");
    up(Kind::Line, line, None, "");
    Kind::ALL.iter().filter_map(|k| b.remove(k)).collect()
}

/// Kutlanan kademeler
#[derive(Default, Serialize, Deserialize)]
pub struct Seen(Vec<(Kind, usize)>);

impl Seen {
    fn path() -> Option<std::path::PathBuf> {
        crate::session::config_dir().map(|d| d.join("badges.json"))
    }

    /// Dosya yoksa None: ilk kez bakılıyor
    pub fn load() -> Option<Self> {
        let text = std::fs::read_to_string(Self::path()?).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self) {
        let (Some(p), Ok(text)) = (Self::path(), serde_json::to_string(self)) else {
            return;
        };
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, text);
    }

    /// Yeni kazanılanlar; hepsi artık kutlanmış sayılır
    pub fn fresh(&mut self, all: &[Badge]) -> Vec<Badge> {
        let mut out = Vec::new();
        for b in all.iter().filter(|b| b.level > 0) {
            match self.0.iter_mut().find(|s| s.0 == b.kind) {
                Some(s) if s.1 >= b.level => {}
                Some(s) => {
                    s.1 = b.level;
                    out.push(b.clone());
                }
                None => {
                    self.0.push((b.kind, b.level));
                    out.push(b.clone());
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(iso: &str) -> i64 {
        crate::util::iso_to_unix(iso).unwrap()
    }

    fn play(iso: &str, id: u64, artist: &str, mins: u64) -> Play {
        Play {
            ts: at(iso),
            id,
            title: format!("t{id}"),
            artist: artist.into(),
            artist_id: None,
            art: None,
            ms: mins * 60_000,
        }
    }

    fn of(v: &[Badge], k: Kind) -> &Badge {
        v.iter().find(|b| b.kind == k).unwrap()
    }

    #[test]
    fn levels_and_their_days() {
        let plays = vec![
            play("2026-12-02T12:00:00Z", 2, "B", 30),
            play("2026-12-01T12:00:00Z", 1, "A", 40), // sırasız da gelebilir
            play("2026-12-03T12:00:00Z", 1, "a", 40),
            play("2026-12-03T13:00:00Z", 1, "A", 40),
            play("2026-12-03T14:00:00Z", 1, "A", 40),
            play("2026-12-09T03:00:00Z", 3, "C", 61),
            play("2026-12-09T06:00:00Z", 3, "C", 1),
        ];
        let b = compute(&plays, 0, 0, 410);
        let day = |iso: &str| Some(at(iso) / 86_400);
        let hours = of(&b, Kind::Hours);
        assert_eq!((hours.have, hours.level, hours.next()), (252, 1, Some(600)));
        assert_eq!(hours.when, day("2026-12-02T00:00:00Z"));
        assert!((hours.progress() - 0.42).abs() < 0.01);
        assert_eq!(
            (of(&b, Kind::Streak).have, of(&b, Kind::Streak).when),
            (3, day("2026-12-03T00:00:00Z"))
        );
        let l = of(&b, Kind::Loop);
        assert_eq!((l.have, l.level, l.who.as_str()), (3, 1, "t1"));
        // büyük küçük harf aynı sanatçı
        let fan = of(&b, Kind::Fan);
        assert_eq!((fan.have, fan.who.as_str()), (160, "A"));
        assert_eq!((of(&b, Kind::Artists).have, of(&b, Kind::Artists).level), (3, 0));
        assert_eq!((of(&b, Kind::Night).have, of(&b, Kind::Night).level), (61, 1));
        assert_eq!(of(&b, Kind::Dawn).level, 1);
        assert_eq!(
            (of(&b, Kind::Marathon).have, of(&b, Kind::Marathon).level),
            (120, 1)
        );
        assert_eq!((of(&b, Kind::Line).level, of(&b, Kind::Quiz).level), (2, 0));
        assert_eq!(b.len(), Kind::ALL.len());
    }

    #[test]
    fn midnight_of_the_new_year() {
        let tz = 3 * 3600;
        // yerel 31 Aralık 23:20, 20 dakika: gece yarısına yarım saatten yakın
        assert_eq!(
            new_year_of(at("2026-12-31T20:20:00Z") + tz, 20 * 60_000),
            Some(2027)
        );
        assert_eq!(
            new_year_of(at("2026-12-31T19:00:00Z") + tz, 5 * 60_000 * 60),
            Some(2027)
        );
        assert_eq!(new_year_of(at("2026-12-31T21:29:00Z") + tz, 60_000), Some(2027));
        assert_eq!(new_year_of(at("2026-12-31T21:31:00Z") + tz, 60_000), None);
        assert_eq!(new_year_of(at("2026-12-30T21:10:00Z") + tz, 60_000), None);
    }

    #[test]
    fn celebrated_once() {
        let plays = vec![play("2026-12-01T12:00:00Z", 1, "A", 61)];
        let all = compute(&plays, 0, 0, 0);
        let mut seen = Seen::default();
        let first: Vec<Kind> = seen.fresh(&all).iter().map(|b| b.kind).collect();
        assert!(first.contains(&Kind::Hours) && first.contains(&Kind::Fan));
        assert!(seen.fresh(&all).is_empty());
        let more = vec![play("2026-12-01T12:00:00Z", 1, "A", 601)];
        let up = seen.fresh(&compute(&more, 0, 0, 0));
        assert!(up.iter().any(|b| b.kind == Kind::Hours && b.level == 2));
        assert!(compute(&[], 0, 0, 0).iter().all(|b| b.level == 0));
    }
}
