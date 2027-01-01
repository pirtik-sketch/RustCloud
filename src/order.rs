//! Rust, order.rs, listelerin sırası — Türkçe alfabeye göre ad ve sanatçı, süre, bu bilgisayarda dinlenme; aynı şarkının
//! listedeki kopyalarını bulma ve birden çok şarkıyı birlikte taşıma

use crate::local::{LocalList, Sort};
use crate::lyrics::norm;
use crate::sc::Track;
use crate::stats::Heard;
use crate::versions;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Alfabe sırası: ç c'den, ğ g'den, ı h'den sonra gelir; sayılar değerine göre
pub fn sort_key(s: &str) -> Vec<u64> {
    const LETTER: u64 = 1 << 40;
    let mut out = Vec::with_capacity(s.len());
    let mut number: Option<u64> = None;
    for c in s.chars().flat_map(|c| match c {
        'I' => 'ı'.to_lowercase(),
        'İ' => 'i'.to_lowercase(),
        c => c.to_lowercase(),
    }) {
        if let Some(d) = c.to_digit(10) {
            let n = number.unwrap_or(0);
            number = Some(n.saturating_mul(10).saturating_add(d as u64).min(LETTER - 2));
            continue;
        }
        if let Some(n) = number.take() {
            out.push(n + 1);
        }
        let (base, after) = match c {
            'ç' | 'ć' | 'č' => ('c', 1),
            'ğ' => ('g', 1),
            'ı' => ('h', 2),
            'ö' | 'ó' | 'ò' | 'ô' => ('o', 1),
            'ş' | 'š' => ('s', 1),
            'ü' | 'ú' | 'ù' | 'û' => ('u', 1),
            'â' | 'á' | 'à' | 'ä' | 'å' | 'ã' => ('a', 1),
            'é' | 'è' | 'ê' | 'ë' => ('e', 1),
            'î' | 'í' | 'ì' | 'ï' => ('i', 1),
            c if c.is_alphabetic() => (c, 0),
            // noktalama ve boşluk: sözcükleri ayırır, sırayı bozmaz
            c if c.is_whitespace() => {
                if out.last().is_some_and(|x| *x != 0) {
                    out.push(0);
                }
                continue;
            }
            _ => continue,
        };
        out.push(LETTER + base as u64 * 4 + after);
    }
    out.extend(number.map(|n| n + 1));
    out
}

/// Gösterilecek sıra: `tracks`taki numaralar
pub fn order(tracks: &[Track], by: Sort, down: bool, heard: &HashMap<u64, Heard>) -> Vec<usize> {
    let mut v: Vec<usize> = (0..tracks.len()).collect();
    let h = |i: usize| heard.get(&tracks[i].id).copied().unwrap_or_default();
    match by {
        Sort::Own => {}
        Sort::Title => v.sort_by_cached_key(|i| sort_key(&tracks[*i].scrobble_names().1)),
        Sort::Artist => v.sort_by_cached_key(|i| {
            let (artist, title) = tracks[*i].scrobble_names();
            (sort_key(&artist), sort_key(&title))
        }),
        Sort::Length => v.sort_by_key(|i| tracks[*i].duration_ms()),
        Sort::Plays => v.sort_by_key(|i| Reverse((h(*i).plays, h(*i).last))),
        Sort::Recent => v.sort_by_key(|i| Reverse(h(*i).last)),
    }
    if down {
        v.reverse();
    }
    v
}

/// Listenin parçaları, listenin kendi sıralamasıyla
pub fn in_order(l: &LocalList) -> Vec<Track> {
    if l.sort == Sort::Own && !l.down {
        return l.tracks.clone();
    }
    let heard = match l.sort {
        Sort::Plays | Sort::Recent => crate::stats::heard(&crate::stats::load()),
        _ => HashMap::new(),
    };
    order(&l.tracks, l.sort, l.down, &heard)
        .into_iter()
        .map(|i| l.tracks[i].clone())
        .collect()
}

/// Aynı şarkının birden çok yüklemesi: her kümede saklanacak olan (en yüksek puanlı) başta. Hâlleri (slowed, canlı…)
/// ayrı şarkı sayılır.
pub fn copies(tracks: &[Track], score: impl Fn(&Track) -> i64) -> Vec<Vec<usize>> {
    // aynı ad ve hâl; içinde sanatçısı ya da süresi tutanlar aynı şarkıdır
    let mut names: HashMap<(String, versions::Kind), Vec<usize>> = HashMap::new();
    for (i, t) in tracks.iter().enumerate() {
        let name = versions::base_name(t);
        if !name.is_empty() {
            names
                .entry((name, versions::kind_of(t.title())))
                .or_default()
                .push(i);
        }
    }
    let artist = |i: usize| norm(&tracks[i].scrobble_names().0);
    let same = |a: usize, b: usize| {
        let (ta, tb) = (&tracks[a], &tracks[b]);
        let off = ta.duration_ms().abs_diff(tb.duration_ms());
        let (x, y) = (artist(a), artist(b));
        let near = !x.is_empty() && !y.is_empty() && (x.contains(&y) || y.contains(&x));
        // remiksler başka kişilerin olabilir: onlarda süre de tutmalı
        let kind = versions::kind_of(ta.title());
        off <= 3_000 || near && off <= 15_000 && kind == versions::Kind::Original
    };
    let mut out: Vec<Vec<usize>> = Vec::new();
    for list in names.into_values().filter(|v| v.len() > 1) {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for i in list {
            match groups.iter_mut().find(|g| same(g[0], i)) {
                Some(g) => g.push(i),
                None => groups.push(vec![i]),
            }
        }
        out.extend(groups.into_iter().filter(|g| g.len() > 1));
    }
    for g in &mut out {
        g.sort_by_key(|i| (Reverse(score(&tracks[*i])), *i));
    }
    out.sort_by_key(|g| g.iter().min().copied());
    out
}

/// Seçilenleri (kimlikleriyle) sıralarını bozmadan `to` aralığının önüne taşır
pub fn move_many(v: &mut Vec<Track>, ids: &HashSet<u64>, to: usize) {
    let before = v.iter().take(to).filter(|t| !ids.contains(&t.id)).count();
    let (moved, mut rest): (Vec<Track>, Vec<Track>) =
        std::mem::take(v).into_iter().partition(|t| ids.contains(&t.id));
    let tail = rest.split_off(before);
    rest.extend(moved);
    rest.extend(tail);
    *v = rest;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u64, title: &str, by: &str, secs: u64) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "duration": secs * 1000,
            "user": { "id": id + 9, "username": by },
        }))
        .unwrap()
    }

    #[test]
    fn turkish_alphabet() {
        let mut v = vec![
            "Şeker",
            "Su",
            "Irmak",
            "İnci",
            "Hava",
            "Çiçek",
            "Cam",
            "Dal",
            "Ümit",
            "Uzun",
            "Öykü",
            "Ot",
            "10 Yıl",
            "2 Gün",
            "“Ada”",
            "Ay Işığı",
            "Aya",
        ];
        v.sort_by_cached_key(|s| sort_key(s));
        assert_eq!(
            v,
            [
                "2 Gün",
                "10 Yıl",
                "“Ada”",
                "Ay Işığı",
                "Aya",
                "Cam",
                "Çiçek",
                "Dal",
                "Hava",
                "Irmak",
                "İnci",
                "Ot",
                "Öykü",
                "Su",
                "Şeker",
                "Uzun",
                "Ümit"
            ]
        );
    }

    #[test]
    fn every_order_and_back() {
        let v = vec![
            t(1, "Zil", "Ayşe", 90),
            t(2, "Ada", "Zeki", 300),
            t(3, "Mor", "Can", 30),
        ];
        let heard = HashMap::from([
            (2, Heard { plays: 4, last: 10 }),
            (3, Heard { plays: 1, last: 90 }),
        ]);
        let go = |s, d| order(&v, s, d, &heard);
        assert_eq!(go(Sort::Own, false), [0, 1, 2]);
        assert_eq!(go(Sort::Own, true), [2, 1, 0]);
        assert_eq!(go(Sort::Title, false), [1, 2, 0]);
        assert_eq!(go(Sort::Artist, false), [0, 2, 1]);
        assert_eq!(go(Sort::Length, true), [1, 0, 2]);
        assert_eq!(go(Sort::Plays, false), [1, 2, 0]);
        assert_eq!(go(Sort::Recent, false), [2, 1, 0]);
        let l = LocalList {
            tracks: v.clone(),
            sort: Sort::Title,
            ..LocalList::default()
        };
        assert_eq!(in_order(&l).iter().map(|t| t.id).collect::<Vec<_>>(), [2, 3, 1]);
    }

    #[test]
    fn finds_copies_but_not_versions() {
        let v = vec![
            t(1, "Gece Treni", "Defne Kara", 200),
            t(2, "Defne Kara - Gece Treni (Official Audio)", "arşiv", 201),
            t(3, "Defne Kara - Gece Treni (slowed)", "arşiv", 240),
            t(4, "Intro", "Ali", 60),
            t(5, "Intro", "Veli", 95), // aynı ad, başka şarkı
            t(6, "Gece Treni", "DEFNE KARA", 208),
            t(7, "Gece Treni (X Remix)", "x", 180),
            t(8, "Gece Treni (Y Remix)", "y", 260),
        ];
        let got = copies(&v, |t| if t.id == 2 { 9 } else { 0 });
        assert_eq!(got, [vec![1, 0, 5]]);
        assert!(copies(&v[3..5], |_| 0).is_empty());
    }

    #[test]
    fn many_move_together() {
        let run = |ids: &[u64], to: usize| {
            let mut v: Vec<Track> = (1..=6).map(|i| t(i, "a", "b", 1)).collect();
            move_many(&mut v, &ids.iter().copied().collect(), to);
            v.iter().map(|t| t.id).collect::<Vec<_>>()
        };
        assert_eq!(run(&[2, 5], 0), [2, 5, 1, 3, 4, 6]);
        assert_eq!(run(&[2, 5], 6), [1, 3, 4, 6, 2, 5]);
        assert_eq!(run(&[2, 5], 3), [1, 3, 2, 5, 4, 6]);
        assert_eq!(run(&[2, 3], 2), [1, 2, 3, 4, 5, 6]);
        assert_eq!(run(&[], 3), [1, 2, 3, 4, 5, 6]);
    }
}
