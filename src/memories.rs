//! Rust, memories.rs, anılar — dinleme kaydından (stats.rs) "geçen ay bugün", "yılın ilk şarkısı", "bir ara takılmıştın"

use crate::stats::Play;
use crate::util::{civil, days_from_civil};
use std::collections::HashMap;

/// Bir gün, içinden birkaç dakika dinlenmişse anıdır
const DAY_MIN_MS: u64 = 3 * 60_000;
/// "Takılmıştın": en az bu kadar çalınmış, bu kadar gündür çalınmamış
const LOVED: u32 = 4;
const QUIET_DAYS: i64 = 14;
/// "Tanıştığınız gün" için
const CLOSE: u32 = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub plays: u32,
    /// son dinlendiği gün
    pub last: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When {
    Week,
    Month,
    ThreeMonths,
    HalfYear,
    /// kaç yıl önce
    Years(i64),
}

/// Eskiden bir "bugün"
#[derive(Clone, Debug)]
pub struct Then {
    pub when: When,
    pub day: i64,
    /// en çok çalınan başta
    pub songs: Vec<Song>,
    pub plays: u32,
    pub ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    FirstOfYear(i64),
    LastOfYear(i64),
    FirstEver,
    /// en çok dinlenen şarkıyla tanışma: o günden beri kaç kez
    Met(u32),
}

/// İlkler ve sonlar
#[derive(Clone, Debug)]
pub struct Moment {
    pub what: What,
    /// yerel saatle, sn
    pub at: i64,
    pub song: Song,
}

#[derive(Default, Debug)]
pub struct Memories {
    pub days: Vec<Then>,
    pub moments: Vec<Moment>,
    pub lost: Vec<Song>,
}

impl Memories {
    pub fn is_empty(&self) -> bool {
        self.days.is_empty() && self.moments.is_empty() && self.lost.is_empty()
    }
}

/// `n` ay önceki aynı gün; o ayda yoksa ayın son günü
fn months_back(day: i64, n: i64) -> i64 {
    let (y, m, d) = civil(day);
    let k = y * 12 + m as i64 - 1 - n;
    let (y, m) = (k.div_euclid(12), k.rem_euclid(12) + 1);
    let next = if m == 12 {
        days_from_civil(y + 1, 1, 1)
    } else {
        days_from_civil(y, m + 1, 1)
    };
    let first = days_from_civil(y, m, 1);
    (first + d as i64 - 1).min(next - 1)
}

fn songs<'a>(plays: impl Iterator<Item = &'a Play>, tz: i64) -> Vec<Song> {
    let mut v: Vec<Song> = Vec::new();
    let mut at: HashMap<u64, usize> = HashMap::new();
    for p in plays {
        let day = (p.ts + tz).div_euclid(86_400);
        let k = *at.entry(p.id).or_insert_with(|| {
            v.push(Song {
                id: p.id,
                title: p.title.clone(),
                artist: p.artist.clone(),
                art: p.art.clone(),
                plays: 0,
                last: day,
            });
            v.len() - 1
        });
        let s = &mut v[k];
        s.plays += 1;
        s.last = s.last.max(day);
        if s.art.is_none() {
            s.art = p.art.clone();
        }
    }
    v.sort_by(|a, b| b.plays.cmp(&a.plays)); // eşitlerde dinlenme sırası kalır
    v
}

/// Geçmişteki "bugün"ler, en yakını başta
pub fn days(plays: &[Play], now: i64, tz: i64) -> Vec<Then> {
    let today = (now + tz).div_euclid(86_400);
    let oldest = plays.iter().map(|p| p.ts + tz).min().unwrap_or(i64::MAX);
    let mut want = vec![
        (When::Week, today - 7),
        (When::Month, months_back(today, 1)),
        (When::ThreeMonths, months_back(today, 3)),
        (When::HalfYear, months_back(today, 6)),
    ];
    let mut y = 1;
    while months_back(today, 12 * y) * 86_400 + 86_399 >= oldest && y < 50 {
        want.push((When::Years(y), months_back(today, 12 * y)));
        y += 1;
    }
    want.into_iter()
        .filter_map(|(when, day)| {
            let of = || plays.iter().filter(|p| (p.ts + tz).div_euclid(86_400) == day);
            let ms: u64 = of().map(|p| p.ms).sum();
            (ms >= DAY_MIN_MS).then(|| Then {
                when,
                day,
                songs: songs(of(), tz),
                plays: of().count() as u32,
                ms,
            })
        })
        .collect()
}

pub fn gather(plays: &[Play], now: i64, tz: i64) -> Memories {
    let mut list: Vec<Play> = plays.iter().filter(|p| p.ts <= now).cloned().collect();
    list.sort_by_key(|p| p.ts);
    let today = (now + tz).div_euclid(86_400);
    let year = civil(today).0;
    let year_of = |p: &Play| civil((p.ts + tz).div_euclid(86_400)).0;
    let moment = |what: What, p: &Play| Moment {
        what,
        at: p.ts + tz,
        song: songs(std::iter::once(p), tz).remove(0),
    };
    let all = songs(list.iter(), tz);
    let mut moments = Vec::new();
    if let Some(p) = list.iter().find(|p| year_of(p) == year) {
        moments.push(moment(What::FirstOfYear(year), p));
    }
    if let Some(p) = list.iter().rev().find(|p| year_of(p) == year - 1) {
        moments.push(moment(What::LastOfYear(year - 1), p));
    }
    if let Some(top) = all.first().filter(|s| s.plays >= CLOSE) {
        if let Some(p) = list.iter().find(|p| p.id == top.id) {
            let mut m = moment(What::Met(top.plays), p);
            m.song = top.clone();
            moments.push(m);
        }
    }
    if let Some(p) = list.first() {
        // yılın ilki ile aynıysa iki kez göstermeye gerek yok
        if moments.iter().all(|m| m.at != p.ts + tz) {
            moments.push(moment(What::FirstEver, p));
        }
    }
    let lost = all
        .into_iter()
        .filter(|s| s.plays >= LOVED && today - s.last >= QUIET_DAYS)
        .take(20)
        .collect();
    Memories {
        days: days(&list, now, tz),
        moments,
        lost,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TZ: i64 = 3 * 3600;

    fn at(iso: &str) -> i64 {
        crate::util::iso_to_unix(iso).unwrap()
    }

    fn play(iso: &str, id: u64, mins: u64) -> Play {
        Play {
            ts: at(iso),
            id,
            title: format!("t{id}"),
            artist: "A".into(),
            artist_id: None,
            art: (id == 1).then(|| "u".into()),
            ms: mins * 60_000,
        }
    }

    #[test]
    fn same_day_in_other_months() {
        let d = |iso: &str| at(&format!("{iso}T00:00:00Z")) / 86_400;
        assert_eq!(months_back(d("2027-01-15"), 1), d("2026-12-15"));
        assert_eq!(months_back(d("2027-03-31"), 1), d("2027-02-28"));
        assert_eq!(months_back(d("2028-02-29"), 12), d("2027-02-28"));
        assert_eq!(months_back(d("2026-12-31"), 1), d("2026-11-30"));
        assert_eq!(months_back(d("2026-06-10"), 6), d("2025-12-10"));
    }

    #[test]
    fn today_back_then() {
        let now = at("2027-01-01T10:00:00Z");
        let plays = vec![
            play("2026-12-25T10:00:00Z", 1, 4),
            play("2026-12-25T11:00:00Z", 2, 4),
            play("2026-12-25T12:00:00Z", 2, 4),
            play("2026-11-30T21:30:00Z", 3, 4), // yerelde 1 Aralık 00:30
            play("2026-10-01T10:00:00Z", 4, 1), // çok kısa
            play("2026-01-01T10:00:00Z", 5, 9),
            play("2025-01-01T10:00:00Z", 6, 9),
        ];
        let v = days(&plays, now, TZ);
        let when: Vec<When> = v.iter().map(|t| t.when).collect();
        assert_eq!(when, [When::Week, When::Month, When::Years(1), When::Years(2)]);
        assert_eq!((v[0].songs[0].id, v[0].songs[0].plays, v[0].plays), (2, 2, 3));
        assert_eq!(v[0].ms, 12 * 60_000);
        assert_eq!(v[1].songs[0].id, 3);
    }

    #[test]
    fn firsts_and_forgotten() {
        let now = at("2027-01-20T10:00:00Z");
        let mut plays = vec![play("2026-12-31T21:10:00Z", 9, 2)]; // yerelde 1 Ocak 00:10
        plays.extend((0..6).map(|k| play(&format!("2026-12-{:02}T10:00:00Z", 10 + k), 1, 3)));
        plays.push(play("2026-12-31T20:00:00Z", 2, 3)); // yerelde 23:00
        plays.extend((0..5).map(|k| play(&format!("2027-01-{:02}T10:00:00Z", 15 + k), 3, 3)));
        let m = gather(&plays, now, TZ);
        let whats: Vec<What> = m.moments.iter().map(|x| x.what).collect();
        assert_eq!(
            whats,
            [What::FirstOfYear(2027), What::LastOfYear(2026), What::Met(6)]
        );
        assert_eq!(m.moments[0].song.id, 9);
        assert_eq!(m.moments[1].song.id, 2);
        assert_eq!((m.moments[2].song.id, m.moments[2].song.plays), (1, 6));
        // 3 numara hâlâ dinleniyor, 1 numara unutuldu
        assert_eq!(m.lost.iter().map(|s| s.id).collect::<Vec<_>>(), [1]);
        assert!(gather(&[], now, TZ).is_empty());
        // tek şarkı: yılın ilki aynı zamanda ilk şarkı
        let one = gather(&plays[..1], now, TZ);
        assert_eq!(one.moments.len(), 1);
    }
}
