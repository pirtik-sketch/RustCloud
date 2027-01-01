//! Rust, blank.rs, sözü tamamla — şarkının hangi satırdan önce susacağını ve yanıltıcı şıkları seçer

use crate::lyrics::{norm, Line};
use crate::util::next_rand;
use std::collections::HashSet;

/// Satırdan önce en az ve en çok bu kadar çalar, ms
const LEAD: std::ops::RangeInclusive<u64> = 6_500..=17_000;
/// Önceki satırla arası: uzun bir ara varsa soru olmaz
const GAP: std::ops::RangeInclusive<u64> = 600..=9_000;
const LONGEST: usize = 72;

#[derive(Debug, PartialEq)]
pub struct Blank {
    /// sorulan satır ve çalmaya başlanan satır
    pub line: usize,
    pub from: usize,
    /// dört şık, karışık sırada; `right` doğrusu
    pub choices: Vec<String>,
    pub right: usize,
}

/// Soru ya da şık olabilecek satır: üç kelime (boşluksuz yazılan dillerde altı harf)
fn says_something(text: &str) -> bool {
    let n = text.chars().count();
    let packed = text.chars().any(|c| ('\u{3040}'..'\u{a000}').contains(&c));
    (text.split_whitespace().count() >= 3 || packed && n >= 6) && n <= LONGEST
}

pub fn pick(lines: &[Line], rng: &mut u64) -> Option<Blank> {
    let names: Vec<String> = lines.iter().map(|l| norm(&l.text)).collect();
    let mut asks: Vec<(usize, usize)> = (2..lines.len())
        .filter(|&i| {
            let gap = lines[i].ms.saturating_sub(lines[i - 1].ms);
            says_something(&lines[i].text)
                && !names[i - 1].is_empty()
                && names[i] != names[i - 1]
                && GAP.contains(&gap)
        })
        .filter_map(|i| {
            let from = (0..i)
                .rev()
                .find(|&j| lines[i].ms - lines[j].ms >= *LEAD.start())?;
            (lines[i].ms - lines[from].ms <= *LEAD.end()).then_some((i, from))
        })
        .collect();
    while !asks.is_empty() {
        let k = (next_rand(rng) % asks.len() as u64) as usize;
        let (i, from) = asks.swap_remove(k);
        // aynı satırın ardından başka yerde gelen satırlar da doğru sayılabilirdi: şık olmasınlar
        let mut out: HashSet<&str> = (1..lines.len())
            .filter(|&j| names[j - 1] == names[i - 1])
            .map(|j| names[j].as_str())
            .collect();
        out.extend(names[from..i].iter().map(String::as_str));
        out.insert(&names[i]);
        let len = |s: &str| s.chars().count() as i64;
        let want = len(&lines[i].text);
        let mut wrong: Vec<(i64, usize)> = (0..lines.len())
            .filter(|&j| says_something(&lines[j].text) && out.insert(&names[j]))
            .map(|j| {
                (
                    (len(&lines[j].text) - want).abs() + (next_rand(rng) % 14) as i64,
                    j,
                )
            })
            .collect();
        if wrong.len() < 3 {
            continue;
        }
        // uzunluğu ele vermesin: benzer uzunlukta olanlar
        wrong.sort_unstable();
        let mut choices: Vec<usize> = wrong.iter().take(3).map(|w| w.1).collect();
        let right = (next_rand(rng) % 4) as usize;
        choices.insert(right, i);
        return Some(Blank {
            line: i,
            from,
            choices: choices.iter().map(|&j| lines[j].text.trim().to_owned()).collect(),
            right,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(text: &[(&str, u64)]) -> Vec<Line> {
        text.iter()
            .map(|(t, ms)| Line {
                ms: *ms,
                text: (*t).to_owned(),
                words: Vec::new(),
                end: 0,
            })
            .collect()
    }

    fn demo() -> Vec<Line> {
        let t = [
            "birinci satır burada",
            "ikinci satır geliyor",
            "üçüncü satır da var",
            "nakarat ilk satırı",
            "nakarat ikinci satırı",
            "beşinci satır uzunca",
            "altıncı satır kısa",
            "nakarat ilk satırı",
            "nakarat başka devam",
            "son satır bu işte",
        ];
        song(
            &t.iter()
                .enumerate()
                .map(|(i, t)| (*t, 10_000 + i as u64 * 3_500))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn asks_a_line_with_four_different_answers() {
        let (l, mut rng) = (demo(), 7);
        for _ in 0..200 {
            let b = pick(&l, &mut rng).unwrap();
            assert_eq!(b.choices.len(), 4);
            assert_eq!(b.choices[b.right], l[b.line].text);
            let all: HashSet<&String> = b.choices.iter().collect();
            assert_eq!(all.len(), 4);
            let lead = l[b.line].ms - l[b.from].ms;
            assert!(LEAD.contains(&lead), "{lead}");
            // az önce çalan satır şık olarak çıkmaz
            assert!(l[b.from..b.line]
                .iter()
                .all(|x| b.choices.iter().all(|c| *c != x.text) || x.text == l[b.line].text));
            // nakaratın öteki devamı da doğru olurdu
            if l[b.line - 1].text == "nakarat ilk satırı" {
                let both = ["nakarat ikinci satırı", "nakarat başka devam"];
                assert_eq!(b.choices.iter().filter(|c| both.contains(&c.as_str())).count(), 1);
            }
        }
    }

    #[test]
    fn short_or_repeating_songs_are_left_out() {
        let mut rng = 3;
        let la = song(&[
            ("la la la", 0),
            ("la la la", 9_000),
            ("la la la", 18_000),
            ("la la la", 27_000),
        ]);
        assert_eq!(pick(&la, &mut rng), None);
        assert_eq!(pick(&demo()[..4], &mut rng), None);
        // satırlar arası çok uzun: araya müzik giriyor
        let slow: Vec<Line> = demo()
            .into_iter()
            .enumerate()
            .map(|(i, l)| Line {
                ms: i as u64 * 20_000,
                ..l
            })
            .collect();
        assert_eq!(pick(&slow, &mut rng), None);
    }
}
