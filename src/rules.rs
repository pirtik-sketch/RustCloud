//! Rust, rules.rs, kendini yenileyen listeler — "en çok dinlediklerim", "unuttuğum beğeniler" gibi bir kurala uyan
//! şarkılar; dinledikçe ve beğendikçe liste kendiliğinden değişir

use crate::lyrics::norm;
use crate::sc::Track;
use crate::stats::Heard;
use crate::util::next_rand;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Nereden seçilecek
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Source {
    /// dinleme kaydı
    #[default]
    Played,
    Likes,
    /// kullanıcının listeleri
    Lists,
    All,
}

/// En son ne zaman dinlendi
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Last {
    #[default]
    Any,
    /// son n günde
    Within(u32),
    /// n gündür hiç
    NotFor(u32),
    Never,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Length {
    #[default]
    Any,
    /// 3 dakikadan kısa
    Short,
    /// 3-10 dakika
    Song,
    /// 20 dakikadan uzun
    Long,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum By {
    #[default]
    Plays,
    Recent,
    /// beğeniliş ya da listeye eklenişe göre, en yeni başta
    Added,
    Name,
    /// her gün başka karışım
    Mixed,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub from: Source,
    pub last: Last,
    pub length: Length,
    /// adında, sanatçısında ya da türünde geçmesi gerekenler
    pub words: String,
    pub by: By,
    pub limit: usize,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            from: Source::Played,
            last: Last::Any,
            length: Length::Any,
            words: String::new(),
            by: By::Plays,
            limit: 50,
        }
    }
}

/// Seçilebilecek şarkılar: her kaynak kendi sırasıyla
pub struct Pool<'a> {
    /// en yeni başta
    pub likes: &'a [Track],
    /// kendini yenileyen listeler hariç; eklenme sırasıyla
    pub lists: Vec<&'a [Track]>,
    /// bilgisi elde olan başka şarkılar (geçmiş, çevrimdışı, önceki sonuç)
    pub known: Vec<&'a [Track]>,
    pub heard: &'a HashMap<u64, Heard>,
}

pub struct Found {
    pub tracks: Vec<Track>,
    /// kurala uyan ama bilgisi elde olmayanlar: SoundCloud'dan istenmeli
    pub missing: Vec<u64>,
}

fn fits_length(l: Length, ms: u64) -> bool {
    const MIN: u64 = 60_000;
    match l {
        Length::Any => true,
        Length::Short => ms < 3 * MIN,
        Length::Song => (3 * MIN..=10 * MIN).contains(&ms),
        Length::Long => ms > 20 * MIN,
    }
}

pub fn run(rule: &Rule, pool: &Pool, now: i64) -> Found {
    // kimlik → bilgisi; `rank`: eklenme sırası, küçük olan daha yeni
    let mut order: Vec<(u64, usize)> = Vec::new();
    let mut seen = HashSet::new();
    let mut info: HashMap<u64, &Track> = HashMap::new();
    let lists = pool.lists.iter().flat_map(|l| l.iter().rev());
    for t in pool.likes.iter().chain(lists.clone()) {
        info.entry(t.id).or_insert(t);
    }
    for t in pool.known.iter().flat_map(|l| l.iter()) {
        info.entry(t.id).or_insert(t);
    }
    let mut put = |id: u64| {
        if seen.insert(id) {
            order.push((id, order.len()));
        }
    };
    if matches!(rule.from, Source::Likes | Source::All) {
        pool.likes.iter().for_each(|t| put(t.id));
    }
    if matches!(rule.from, Source::Lists | Source::All) {
        lists.for_each(|t| put(t.id));
    }
    if matches!(rule.from, Source::Played | Source::All) {
        let mut v: Vec<(&u64, &Heard)> = pool.heard.iter().collect();
        v.sort_by_key(|(id, h)| (std::cmp::Reverse(h.last), **id));
        v.iter().for_each(|(id, _)| put(**id));
    }
    let words: Vec<String> = norm(&rule.words)
        .split(' ')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect();
    let days = |n: u32| now - n as i64 * 86_400;
    let heard = |id: u64| pool.heard.get(&id);
    order.retain(|(id, _)| {
        let h = heard(*id);
        let ok = match rule.last {
            Last::Any => true,
            Last::Within(n) => h.is_some_and(|h| h.last >= days(n)),
            Last::NotFor(n) => h.map_or(true, |h| h.last < days(n)),
            Last::Never => h.is_none(),
        };
        ok && info.get(id).map_or(words.is_empty(), |t| {
            let text = norm(&format!(
                "{} {} {}",
                t.title(),
                t.artist(),
                t.genre.as_deref().unwrap_or("")
            ));
            fits_length(rule.length, t.duration_ms()) && words.iter().all(|w| text.contains(w.as_str()))
        })
    });
    match rule.by {
        By::Plays => order.sort_by_key(|(id, k)| {
            let h = heard(*id);
            (
                std::cmp::Reverse(h.map_or(0, |h| h.plays)),
                std::cmp::Reverse(h.map_or(0, |h| h.last)),
                *k,
            )
        }),
        By::Recent => order.sort_by_key(|(id, k)| (std::cmp::Reverse(heard(*id).map_or(0, |h| h.last)), *k)),
        By::Added => {}
        By::Name => {
            order.sort_by_cached_key(|(id, _)| info.get(id).map(|t| (norm(t.title()), norm(t.artist()))))
        }
        By::Mixed => {
            let mut seed = now.div_euclid(86_400) as u64 ^ 0x9E37_79B9_7F4A_7C15;
            order.sort_by_key(|(id, _)| *id); // karışım yalnızca güne bağlı olsun
            for i in (1..order.len()).rev() {
                order.swap(i, (next_rand(&mut seed) % (i as u64 + 1)) as usize);
            }
        }
    }
    order.truncate(rule.limit.max(1));
    Found {
        tracks: order
            .iter()
            .filter_map(|(id, _)| info.get(id).map(|t| (*t).clone()))
            .collect(),
        missing: order
            .iter()
            .map(|x| x.0)
            .filter(|id| !info.contains_key(id))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u64, title: &str, mins: u64) -> Track {
        Track {
            id,
            title: Some(title.into()),
            duration: Some(mins * 60_000),
            genre: (id % 2 == 0).then(|| "Lofi".into()),
            ..Track::default()
        }
    }

    const NOW: i64 = 1_800_000_000;

    fn ids(f: &Found) -> Vec<u64> {
        f.tracks.iter().map(|t| t.id).collect()
    }

    #[test]
    fn rules_pick_what_they_say() {
        let likes = vec![t(1, "Çiçek", 4), t(2, "Ada", 2), t(3, "Set", 60)];
        let list = vec![t(4, "Bahar", 4), t(5, "Zil", 5)];
        let h = |plays, back: i64| Heard {
            plays,
            last: NOW - back * 86_400,
        };
        let heard = HashMap::from([(1, h(9, 40)), (2, h(3, 2)), (4, h(5, 1)), (77, h(20, 3))]);
        let known = vec![t(77, "Eski dost", 4)];
        let pool = |k| Pool {
            likes: &likes,
            lists: vec![&list],
            known: k,
            heard: &heard,
        };
        let go = |r: Rule| run(&r, &pool(vec![&known]), NOW);
        let base = Rule::default();
        assert_eq!(ids(&go(base.clone())), [77, 1, 4, 2]);
        // bilgisi olmayan istenir
        let f = run(&base, &pool(vec![]), NOW);
        assert_eq!((ids(&f), f.missing), (vec![1, 4, 2], vec![77]));
        let likes_only = |last, by| Rule {
            from: Source::Likes,
            last,
            by,
            ..Rule::default()
        };
        assert_eq!(ids(&go(likes_only(Last::NotFor(30), By::Plays))), [1, 3]);
        assert_eq!(ids(&go(likes_only(Last::Never, By::Added))), [3]);
        assert_eq!(ids(&go(likes_only(Last::Any, By::Name))), [2, 1, 3]);
        assert_eq!(ids(&go(likes_only(Last::Within(7), By::Recent))), [2]);
        // listede son eklenen başta
        let lists = Rule {
            from: Source::Lists,
            by: By::Added,
            ..Rule::default()
        };
        assert_eq!(ids(&go(lists)), [5, 4]);
        let long = Rule {
            from: Source::All,
            length: Length::Long,
            ..Rule::default()
        };
        assert_eq!(ids(&go(long)), [3]);
        let word = Rule {
            from: Source::All,
            words: "LOFİ ada".into(),
            ..Rule::default()
        };
        assert_eq!(ids(&go(word)), [2]);
        let few = Rule {
            limit: 2,
            ..Rule::default()
        };
        assert_eq!(ids(&go(few)).len(), 2);
    }

    #[test]
    fn mixed_changes_daily() {
        let likes: Vec<Track> = (1..40).map(|i| t(i, &format!("p{i}"), 3)).collect();
        let heard = HashMap::new();
        let at = |now: i64| {
            let pool = Pool {
                likes: &likes,
                lists: vec![],
                known: vec![],
                heard: &heard,
            };
            let r = Rule {
                from: Source::Likes,
                by: By::Mixed,
                ..Rule::default()
            };
            ids(&run(&r, &pool, now))
        };
        assert_eq!(at(NOW), at(NOW + 60));
        assert_ne!(at(NOW), at(NOW + 86_400));
        assert_eq!(at(NOW).len(), 39);
    }
}
