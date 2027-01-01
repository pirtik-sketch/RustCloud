//! Rust, versions.rs, şarkının hâlleri — adından slowed, sped up, remix, canlı, akustik, enstrümantal, cover ya da 8D
//! olduğunu anlar; aynı şarkının öteki hâllerini arar ve kümeler

use crate::lyrics::norm;
use crate::sc::{Res, Sc, Track};
use std::collections::HashSet;

/// Her hâlden gösterilen en fazla yükleme
const EACH: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Original,
    Slowed,
    SpedUp,
    Remix,
    Live,
    Acoustic,
    Instrumental,
    Cover,
    EightD,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Original,
        Kind::Slowed,
        Kind::SpedUp,
        Kind::Remix,
        Kind::Live,
        Kind::Acoustic,
        Kind::Instrumental,
        Kind::Cover,
        Kind::EightD,
    ];
}

/// Nerede geçerse geçsin anlamı belli olanlar (norm edilmiş); önce gelen kazanır
const SURE: &[(Kind, &[&str])] = &[
    (Kind::EightD, &["8d", "8d audio", "16d", "8d version", "8d tunes"]),
    (
        Kind::Slowed,
        &[
            "slowed",
            "daycore",
            "yavaslatilmis",
            "super slowed",
            "slowed down",
        ],
    ),
    (
        Kind::SpedUp,
        &[
            "sped up",
            "spedup",
            "speed up",
            "speedup",
            "nightcore",
            "hizlandirilmis",
            "sped",
        ],
    ),
    (
        Kind::Instrumental,
        &["instrumental", "enstrumantal", "karaoke", "instrumentals"],
    ),
    (
        Kind::Remix,
        &[
            "remix",
            "rmx",
            "bootleg",
            "mashup",
            "remiks",
            "extended mix",
            "club mix",
        ],
    ),
    (Kind::Acoustic, &["acoustic", "akustik", "unplugged", "accoustic"]),
    (
        Kind::Live,
        &[
            "live at",
            "live from",
            "live in",
            "live on",
            "live session",
            "live performance",
            "canli performans",
            "konser",
            "concert",
        ],
    ),
];
/// Yalnızca ek olarak yazılmışsa: parantezde, tireden sonra ya da en sonda
const MAYBE: &[(Kind, &[&str])] = &[
    (Kind::Live, &["live", "canli"]),
    (Kind::Cover, &["cover", "covered", "cover by", "yorumu"]),
    (
        Kind::Remix,
        &[
            "edit", "flip", "vip", "mix", "refix", "techno", "house", "dnb", "jersey",
        ],
    ),
    (
        Kind::Acoustic,
        &["piano", "piyano", "piano version", "guitar", "gitar", "stripped"],
    ),
    (Kind::Slowed, &["slow", "yavas", "slow version", "slow reverb"]),
    (Kind::SpedUp, &["fast", "hizli", "fast version", "speed"]),
    (Kind::Instrumental, &["beat", "altyapi", "inst"]),
];

fn has(text: &str, phrase: &str) -> bool {
    format!(" {text} ").contains(&format!(" {phrase} "))
}

/// Başlığın ek kısmı: parantez içleri ve son tireden sonrası
fn extras(title: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in title.chars() {
        match c {
            '(' | '[' | '{' => {
                depth += 1;
                out.push(' ');
            }
            ')' | ']' | '}' => depth = (depth - 1).max(0),
            c if depth > 0 => out.push(c),
            _ => {}
        }
    }
    // "Sanatçı - Şarkı - Canlı": ilk tire ada ait
    let flat = title.split(['(', '[', '{']).next().unwrap_or_default();
    let flat = flat.replace(['–', '—', '|'], "-");
    if let Some(last) = flat.split(" - ").skip(2).last() {
        out.push(' ');
        out.push_str(last);
    }
    out
}

pub fn kind_of(title: &str) -> Kind {
    let all = norm(title);
    for (k, words) in SURE {
        if words.iter().any(|w| has(&all, w)) {
            return *k;
        }
    }
    let extra = norm(&extras(title));
    for (k, words) in MAYBE {
        if words.iter().any(|w| has(&extra, w)) {
            return *k;
        }
    }
    // "… cover", "… live": en sonda tek başına
    let last = all.rsplit(' ').next().unwrap_or_default();
    match last {
        "cover" => Kind::Cover,
        "live" | "canli" if all.split(' ').count() > 2 => Kind::Live,
        _ => Kind::Original,
    }
}

/// Aramada ve karşılaştırmada şarkının adı: ekler ve hâl sözcükleri olmadan
pub fn base_name(t: &Track) -> String {
    let (_, title) = t.scrobble_names();
    let cut = title.split(['(', '[', '{']).next().unwrap_or_default().trim();
    let s = norm(if cut.is_empty() { &title } else { cut });
    let mut s = format!(" {s} ");
    for (_, words) in SURE {
        for w in words.iter().filter(|w| w.contains(' ')).chain(words.iter()) {
            s = s.replace(&format!(" {w} "), " ");
        }
    }
    for w in [
        "reverb",
        "reverbed",
        "bass boosted",
        "remastered",
        "official audio",
        "audio",
    ] {
        s = s.replace(&format!(" {w} "), " ");
    }
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        norm(&title)
    } else {
        s
    }
}

/// Adında geçen ama ayırt etmeyen sözcükler
fn plain(w: &str) -> bool {
    w.len() < 2
        || matches!(
            w,
            "the" | "feat" | "ft" | "and" | "ve" | "prod" | "by" | "dj" | "official" | "music"
        )
}

/// Aday aynı şarkı mı: adı geçmeli; ad kısaysa sanatçısı da. "Şarkı - Sanatçı" diye yazılmışsa ikisi yer değiştirir.
fn same_song(base: &str, artist: &str, c: &Track) -> bool {
    let title = norm(c.title());
    let by = format!("{title} {}", norm(c.artist()));
    let known = artist.split(' ').any(|w| !plain(w) && has(&by, w));
    let swapped = artist.split(' ').any(|w| !plain(w)) && has(&title, artist) && has(&by, base);
    swapped || has(&title, base) && (known || base.split(' ').count() >= 4)
}

/// Bulunanları hâllerine göre kümele; `want`ın kendisi, çalınamayanlar ve tekrarlar elenir
pub fn group(want: &Track, found: impl IntoIterator<Item = Track>) -> Vec<(Kind, Vec<Track>)> {
    let base = base_name(want);
    let artist = norm(&want.scrobble_names().0);
    let mut ids = HashSet::from([want.id]);
    let mut twins = HashSet::new();
    let mut out: Vec<(Kind, Vec<Track>)> = Kind::ALL.iter().map(|k| (*k, Vec::new())).collect();
    for t in found {
        let bad = !t.is_playable() || t.is_preview();
        if bad || !ids.insert(t.id) || !same_song(&base, &artist, &t) {
            continue;
        }
        if !twins.insert((norm(t.title()), t.duration_ms() / 2000)) {
            continue;
        }
        let kind = kind_of(t.title());
        if let Some(g) = out.iter_mut().find(|g| g.0 == kind) {
            g.1.push(t);
        }
    }
    for (_, v) in &mut out {
        v.sort_by_key(|t| std::cmp::Reverse(t.playback_count.unwrap_or(0)));
        v.truncate(EACH);
    }
    out.retain(|g| !g.1.is_empty());
    out
}

/// Aranacaklar
pub fn queries(t: &Track) -> Vec<String> {
    let base = base_name(t);
    let (artist, title) = t.scrobble_names();
    let artist = norm(&artist);
    let whole = if has(&base, &artist) || artist.is_empty() {
        base
    } else {
        format!("{artist} {base}")
    };
    let turkish = format!("{artist} {title} {}", t.title())
        .chars()
        .any(|c| "ğşıİĞŞ".contains(c));
    let mut words = vec![
        "slowed",
        "sped up",
        "remix",
        "live",
        "acoustic",
        "instrumental",
        "cover",
    ];
    if turkish {
        words.extend(["canlı", "akustik", "enstrümantal"]);
    }
    let mut out = vec![whole.clone()];
    out.extend(words.into_iter().map(|w| format!("{whole} {w}")));
    out
}

/// SoundCloud'da ara ve kümele; birkaç arama yürümezse ötekiler yeter
pub fn find(sc: &Sc, t: &Track) -> Res<Vec<(Kind, Vec<Track>)>> {
    let list = queries(t);
    let mut all = Vec::new();
    let mut failed = None;
    for part in list.chunks(4) {
        let got: Vec<Res<Vec<Track>>> = std::thread::scope(|s| {
            let jobs: Vec<_> = part.iter().map(|q| s.spawn(|| sc.search(q, 0))).collect();
            jobs.into_iter().filter_map(|j| j.join().ok()).collect()
        });
        for r in got {
            match r {
                Ok(v) => all.extend(v),
                Err(e) => failed = Some(e),
            }
        }
    }
    match failed {
        Some(e) if all.is_empty() => Err(e),
        _ => Ok(group(t, all)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u64, title: &str, by: &str, plays: u64) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "duration": 200_000 + id * 7000, "playback_count": plays,
            "user": { "id": id + 9, "username": by },
            "media": { "transcodings": [{
                "url": "x", "preset": "aac_160k",
                "format": { "protocol": "hls", "mime_type": "audio/mp4; codecs=\"mp4a.40.2\"" }
            }] }
        }))
        .unwrap()
    }

    #[test]
    fn titles_tell_the_version() {
        for (title, k) in [
            ("Gece Treni", Kind::Original),
            ("Gece Treni (slowed + reverb)", Kind::Slowed),
            ("Defne Kara - Gece Treni slowed", Kind::Slowed),
            ("gece treni (yavaşlatılmış)", Kind::Slowed),
            ("Gece Treni [Sped Up]", Kind::SpedUp),
            ("Nightcore - Gece Treni", Kind::SpedUp),
            ("Gece Treni (DJ X Remix)", Kind::Remix),
            ("Gece Treni (Bass Edit)", Kind::Remix),
            ("Gece Treni (Canlı)", Kind::Live),
            ("Defne Kara - Gece Treni - Canlı Performans", Kind::Live),
            ("Gece Treni live", Kind::Live),
            ("Gece Treni (Akustik)", Kind::Acoustic),
            ("Gece Treni (piano)", Kind::Acoustic),
            ("Gece Treni Enstrümantal", Kind::Instrumental),
            ("Gece Treni cover", Kind::Cover),
            ("Gece Treni (cover by Ece)", Kind::Cover),
            ("Gece Treni 8D Audio", Kind::EightD),
            // hâl değil, adın parçası
            ("Live Forever", Kind::Original),
            ("Canlı Yayın", Kind::Original),
            ("Fast Car", Kind::Original),
            ("Under Cover of Night", Kind::Original),
            ("Mix Tape", Kind::Original),
        ] {
            assert_eq!(kind_of(title), k, "{title}");
        }
    }

    #[test]
    fn base_names() {
        for (title, b) in [
            ("Defne Kara - Gece Treni (slowed + reverb)", "gece treni"),
            ("Gece Treni slowed reverb", "gece treni"),
            ("Gece Treni sped up", "gece treni"),
            ("(Slowed)", "slowed"),
        ] {
            assert_eq!(base_name(&t(1, title, "x", 0)), b, "{title}");
        }
    }

    #[test]
    fn grouped_by_kind() {
        let want = t(1, "Defne Kara - Gece Treni (slowed)", "yükleyen", 5);
        let g = group(
            &want,
            vec![
                want.clone(),
                t(2, "Gece Treni", "Defne Kara", 900),
                t(3, "Defne Kara - Gece Treni sped up", "biri", 10),
                t(4, "Defne Kara - Gece Treni (Sped Up)", "öteki", 800),
                t(5, "Gece Treni", "başka sanatçı", 9_999), // aynı ad, başka şarkı
                t(6, "Defne Kara - Sabah Vapuru", "Defne Kara", 1),
                t(7, "Gece Treni (Ali Remix)", "DEFNE KARA", 3),
                t(2, "Gece Treni", "Defne Kara", 900),
            ],
        );
        let shape: Vec<(Kind, Vec<u64>)> = g
            .iter()
            .map(|(k, v)| (*k, v.iter().map(|t| t.id).collect()))
            .collect();
        assert_eq!(
            shape,
            [
                (Kind::Original, vec![2]),
                (Kind::SpedUp, vec![4, 3]),
                (Kind::Remix, vec![7])
            ]
        );
        // "Şarkı - Sanatçı" düzeninde yazılmış olandan da aslı bulunur
        let turned = t(9, "Gece Treni - Defne Kara (sped up)", "hızlı şarkılar", 5);
        let g = group(
            &turned,
            vec![
                t(2, "Gece Treni", "Defne Kara", 900),
                t(5, "Gece Treni", "başkası", 1),
            ],
        );
        assert_eq!((g.len(), g[0].0, g[0].1[0].id), (1, Kind::Original, 2));
        let q = queries(&t(1, "Gece Treni (slowed)", "Defne Kara", 0));
        assert_eq!(q[0], "defne kara gece treni");
        assert!(q.contains(&"defne kara gece treni remix".to_owned()) && q.len() == 8);
        assert!(queries(&t(1, "Yağmur", "Işık", 0)).contains(&"isik yagmur canlı".to_owned()));
    }
}
