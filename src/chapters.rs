//! Rust, chapters.rs, set modu — DJ seti, miks ve podcast açıklamalarındaki (ya da bir yorumdaki) parça listesini
//! okuyup bölümlere ayırır. Zamanlı listede her bölümün başladığı an bilinir; zamansız liste yalnızca sıralamadır.

/// Setin bir bölümü
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    /// başladığı an, ms (zamansız listede 0)
    pub ms: u64,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracklist {
    pub items: Vec<Chapter>,
    pub timed: bool,
}

impl Tracklist {
    /// Verilen anda çalan bölüm
    pub fn at(&self, ms: u64) -> Option<usize> {
        if !self.timed {
            return None;
        }
        self.items.iter().rposition(|c| c.ms <= ms)
    }

    /// Önceki/sonraki bölümün başlangıcı. Bölümün ilk 3 saniyesi geçtiyse "önceki" bölümün başına döner.
    pub fn jump(&self, ms: u64, forward: bool) -> Option<u64> {
        if !self.timed {
            return None;
        }
        if forward {
            return self.items.iter().find(|c| c.ms > ms).map(|c| c.ms);
        }
        let back = ms.saturating_sub(3000);
        self.items.iter().rev().find(|c| c.ms < back).map(|c| c.ms)
    }
}

/// Zamansız liste yalnızca bu kadar uzun kayıtlarda anlamlı (kısa parçada albüm listesi olur)
const LONG: u64 = 10 * 60_000;
const MIN_ITEMS: usize = 3;
const TITLE_MAX: usize = 140;

struct Stamp {
    from: usize,
    to: usize,
    ms: u64,
    /// saat hanesi de var mı ("1:02:03")
    full: bool,
}

/// Satırdaki "3:45", "75:30", "1:02:10" biçimli zamanlar
fn stamps(line: &str) -> Vec<Stamp> {
    let b = line.as_bytes();
    let digits = |at: usize| b[at..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let n = digits(i);
        if n == 0 {
            i += 1;
            continue;
        }
        let glued = i > 0 && (b[i - 1] == b':' || b[i - 1] == b'.' || b[i - 1].is_ascii_alphanumeric());
        let mut parts = vec![(i, n)];
        let mut end = i + n;
        while parts.len() < 3 && b.get(end) == Some(&b':') && digits(end + 1) == 2 {
            parts.push((end + 1, 2));
            end += 3;
        }
        let tail = b.get(end).copied().unwrap_or(b' ');
        let ok = !glued && n <= 3 && parts.len() >= 2 && tail != b':' && !tail.is_ascii_alphanumeric();
        if ok {
            let v: Vec<u64> = parts
                .iter()
                .map(|(a, n)| line[*a..a + n].parse().unwrap_or(0))
                .collect();
            let fits = v[1..].iter().all(|x| *x < 60);
            let secs = v.iter().fold(0, |s, x| s * 60 + x);
            if fits {
                out.push(Stamp {
                    from: i,
                    to: end,
                    ms: secs * 1000,
                    full: v.len() == 3,
                });
            }
        }
        i = end;
    }
    out
}

/// "01.", "3)", "#7", "12 -" gibi baştaki sıra numarası; (numara, kalan)
fn numbered(s: &str) -> Option<(u32, &str)> {
    let t = s.trim_start().trim_start_matches(['#', '[', '(']);
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 || n > 3 {
        return None;
    }
    let rest = &t[n..];
    let after = rest.trim_start_matches(['.', ')', ']', ':']);
    let dash = rest.trim_start().starts_with(['-', '–', '—', '|']) && t.starts_with('0');
    if after.len() == rest.len() && !dash {
        return None;
    }
    // "10.000 Hz" gibi sayılar sıra numarası değildir
    if after.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    t[..n].parse().ok().map(|v| (v, after))
}

/// Başlığın kenarlarındaki ayraçları, boş parantezleri ve sıra numarasını at
fn clean(s: &str) -> String {
    let edge = |c: char| c.is_whitespace() || "-–—|:•·*►▶»>~/\\,;_=+".contains(c);
    let mut t = s.trim_matches(edge);
    if let Some((_, rest)) = numbered(t) {
        t = rest.trim_matches(edge);
    }
    let mut t = t.replace("[]", "").replace("()", "");
    // zaman damgası çıkınca tek kalan parantezler
    for (open, close) in [('[', ']'), ('(', ')')] {
        let (o, c) = (t.matches(open).count(), t.matches(close).count());
        if o < c && t.starts_with(close) {
            t.remove(0);
        } else if o > c && t.ends_with(open) {
            t.pop();
        }
    }
    let t = t.trim_matches(edge);
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.contains("://") || !t.chars().any(char::is_alphabetic) {
        return String::new();
    }
    t.chars().take(TITLE_MAX).collect()
}

/// Bir satırdaki (an, başlık, saat hanesi var mı) üçlüleri
fn timed_line(line: &str) -> Vec<(u64, String, bool)> {
    let st = stamps(line);
    let tail = |k: usize| &line[st[k].to..st.get(k + 1).map_or(line.len(), |n| n.from)];
    let head = |k: usize| &line[if k == 0 { 0 } else { st[k - 1].to }..st[k].from];
    let longer = |a: String, b: String| {
        if b.chars().count() > a.chars().count() {
            b
        } else {
            a
        }
    };
    match st.len() {
        0 => Vec::new(),
        1 => vec![(st[0].ms, longer(clean(tail(0)), clean(head(0))), st[0].full)],
        // "00:00 - 03:45 Başlık": aralık, başladığı an yeter
        2 if clean(tail(0)).is_empty() && st[1].ms > st[0].ms => {
            vec![(st[0].ms, longer(clean(tail(1)), clean(head(0))), st[0].full)]
        }
        n => {
            let after = !clean(tail(n - 1)).is_empty();
            (0..n)
                .map(|k| {
                    let t = if after { tail(k) } else { head(k) };
                    (st[k].ms, clean(t), st[k].full)
                })
                .collect()
        }
    }
}

fn timed(text: &str, dur_ms: u64) -> Option<Vec<Chapter>> {
    let end = if dur_ms == 0 { u64::MAX } else { dur_ms };
    let mut full = false;
    let (mut best, mut run): (Vec<Chapter>, Vec<Chapter>) = Default::default();
    for (ms, title, f) in text.lines().flat_map(timed_line) {
        if title.is_empty() || ms >= end {
            continue;
        }
        full |= f;
        match run.last() {
            Some(l) if ms == l.ms => continue,
            Some(l) if ms < l.ms => {
                if run.len() > best.len() {
                    best = std::mem::take(&mut run);
                } else {
                    run.clear();
                }
            }
            _ => {}
        }
        run.push(Chapter { ms, title });
    }
    if run.len() > best.len() {
        best = run;
    }
    if best.len() < MIN_ITEMS {
        return None;
    }
    // uzun sette "0:00 0:05 … 1:52" dakika:saniye değil saat:dakikadır
    let last = best.last().map_or(0, |c| c.ms);
    if !full && dur_ms >= 2 * LONG && last < dur_ms / 12 && last * 60 < dur_ms && last * 60 > dur_ms * 2 / 5 {
        for c in &mut best {
            c.ms *= 60;
        }
    }
    // "20:00 DJ A, 21:00 DJ B" gibi etkinlik saatleri bölüm değildir: liste başa yakın bir yerde başlar
    let first = best[0].ms;
    (first <= 6 * 60_000 || first <= dur_ms * 15 / 100).then_some(best)
}

const HEADS: [&str; 9] = [
    "tracklist",
    "track list",
    "tracklisting",
    "setlist",
    "set list",
    "parça listesi",
    "şarkı listesi",
    "çalınanlar",
    "tracks:",
];

fn is_song(line: &str) -> bool {
    [" - ", " – ", " — "].iter().any(|s| line.contains(s))
}

fn untimed(text: &str) -> Option<Vec<Chapter>> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut out: Vec<String> = Vec::new();
    let head = lines.iter().position(|l| {
        let low = l.to_lowercase();
        HEADS.iter().any(|h| low.contains(h)) && !is_song(l)
    });
    if let Some(h) = head {
        let (mut blank, mut bad) = (0, 0);
        for l in &lines[h + 1..] {
            if l.is_empty() {
                blank += 1;
                if blank > 2 {
                    break;
                }
                continue;
            }
            blank = 0;
            let t = clean(l);
            if t.is_empty() || !(is_song(l) || numbered(l).is_some()) {
                bad += 1;
                if bad > 1 {
                    break;
                }
                continue;
            }
            out.push(t);
        }
    }
    if out.len() < MIN_ITEMS {
        // başlık yok: 1, 2, 3… diye giden şarkı satırları
        out.clear();
        for l in &lines {
            match numbered(l) {
                Some((n, _)) if n as usize == out.len() + 1 && is_song(l) => out.push(clean(l)),
                Some((1, _)) if is_song(l) => out = vec![clean(l)],
                _ => {}
            }
        }
        if out.len() <= MIN_ITEMS {
            return None;
        }
    }
    let items = out.into_iter().map(|title| Chapter { ms: 0, title });
    Some(items.collect())
}

/// Metindeki parça listesi. `dur_ms`: kaydın süresi (bilinmiyorsa 0)
pub fn parse(text: &str, dur_ms: u64) -> Option<Tracklist> {
    if let Some(items) = timed(text, dur_ms) {
        return Some(Tracklist { items, timed: true });
    }
    if dur_ms < LONG {
        return None;
    }
    untimed(text).map(|items| Tracklist { items, timed: false })
}

/// Yorumlar arasındaki en uzun zamanlı liste: (kaçıncı yorum, liste)
pub fn from_comments<'a>(bodies: impl Iterator<Item = &'a str>, dur_ms: u64) -> Option<(usize, Tracklist)> {
    bodies
        .enumerate()
        .filter(|(_, b)| b.matches(':').count() >= MIN_ITEMS)
        .filter_map(|(i, b)| timed(b, dur_ms).map(|items| (i, Tracklist { items, timed: true })))
        .max_by_key(|(i, t)| (t.items.len(), std::cmp::Reverse(*i)))
}

/// "ID - ID", "unknown" gibi adı bilinmeyenler aranamaz
pub fn is_unknown(title: &str) -> bool {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .all(|w| {
            matches!(
                w,
                "id" | "unknown" | "unreleased" | "intro" | "outro" | "bilinmiyor"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3_600_000;

    fn list(text: &str, dur: u64) -> Vec<(u64, String)> {
        parse(text, dur)
            .filter(|t| t.timed)
            .map(|t| t.items.into_iter().map(|c| (c.ms / 1000, c.title)).collect())
            .unwrap_or_default()
    }

    fn eq(got: Vec<(u64, String)>, want: &[(u64, &str)]) {
        let got: Vec<(u64, &str)> = got.iter().map(|(a, b)| (*a, b.as_str())).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn common_layouts() {
        let want = [(0, "Ada - Bir"), (225, "Bora – İki (Remix)"), (3730, "Can - Üç")];
        eq(
            list(
                "Akşam seti\n\nTracklist:\n00:00 Ada - Bir\n03:45 Bora – İki (Remix)\n1:02:10 Can - Üç\n\nSağ olun",
                2 * HOUR,
            ),
            &want,
        );
        eq(
            list(
                "[00:00] Ada - Bir\n[03:45] Bora – İki (Remix)\n[1:02:10] Can - Üç",
                2 * HOUR,
            ),
            &want,
        );
        eq(
            list(
                "01. 00:00 | Ada - Bir\n02. 03:45 | Bora – İki (Remix)\n03. 1:02:10 | Can - Üç",
                2 * HOUR,
            ),
            &want,
        );
        eq(
            list(
                "1) Ada - Bir (00:00)\n2) Bora – İki (Remix) [03:45]\n3) Can - Üç 1:02:10",
                2 * HOUR,
            ),
            &want,
        );
        eq(
            list(
                "00:00 - 03:45 Ada - Bir\n03:45 - 62:10 Bora – İki (Remix)\n62:10 - 75:00 Can - Üç",
                2 * HOUR,
            ),
            &want,
        );
        eq(
            list(
                "00:00 Ada - Bir / 03:45 Bora – İki (Remix) / 1:02:10 Can - Üç",
                2 * HOUR,
            ),
            &want,
        );
        eq(
            list(
                "Ada - Bir 00:00, Bora – İki (Remix) 03:45, Can - Üç 1:02:10",
                2 * HOUR,
            ),
            &want,
        );
    }

    #[test]
    fn numbers_in_titles_survive() {
        eq(
            list(
                "0:00 2Pac - Changes\n4:10 50 Cent - In Da Club\n8:00 Blink-182 - 1.000 km\n9:30 99 Problems",
                HOUR,
            ),
            &[
                (0, "2Pac - Changes"),
                (250, "50 Cent - In Da Club"),
                (480, "Blink-182 - 1.000 km"),
                (570, "99 Problems"),
            ],
        );
    }

    #[test]
    fn hours_and_minutes_in_a_long_set() {
        let got = list("0:00 A - a\n0:07 B - b\n0:52 C - c\n1:48 D - d", 2 * HOUR);
        assert_eq!(got.last().unwrap().0, 108 * 60);
        // kısa parçada aynı yazı dakika:saniyedir
        let got = list("0:00 A - a\n0:07 B - b\n0:52 C - c\n1:48 D - d", 200_000);
        assert_eq!(got.last().unwrap().0, 108);
    }

    #[test]
    fn not_a_tracklist() {
        // etkinlik saatleri
        assert!(list("Cuma:\n20:00 DJ Ada\n21:00 DJ Bora\n22:00 DJ Can", HOUR).is_empty());
        assert!(list("Hafta içi 10:00 - 18:00 açığız", HOUR).is_empty());
        // süreden uzun, bağlantı ve iki kayıt
        assert!(list("0:00 A - a\n1:00 B - b\n59:00 C - c", 120_000).is_empty());
        assert!(list("0:00 https://a.b\n1:00 https://c.d\n2:00 https://e.f", HOUR).is_empty());
        assert!(parse("bugün 3 gün oldu, 1:1 kopya", HOUR).is_none());
        // kısa parçada albüm listesi bölüm sayılmaz
        assert!(parse("Tracklist:\n1. A - a\n2. B - b\n3. C - c\n4. D - d", 180_000).is_none());
        // bozuk zamanlar ve çok baytlı harfler çökmemeli
        assert!(parse("99:99 ş\n1:7\n::\n12345:67 ğ\n0:0ö", HOUR).is_none());
    }

    #[test]
    fn repeated_lists_keep_the_longest_run() {
        let got = list(
            "Bölümler 0:10 giriş 0:20 orta\n0:00 A - a\n5:00 B - b\n9:00 C - c\n12:00 D - d",
            HOUR,
        );
        eq(
            got,
            &[(0, "A - a"), (300, "B - b"), (540, "C - c"), (720, "D - d")],
        );
    }

    #[test]
    fn untimed_lists() {
        let t = parse(
            "Yeni miks!\nTRACKLIST\n\n1. Ada - Bir\n2. Bora - İki\n\n3. Can - Üç\nTeşekkürler\nInstagram: x",
            HOUR,
        )
        .unwrap();
        assert!(!t.timed);
        let names: Vec<_> = t.items.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(names, ["Ada - Bir", "Bora - İki", "Can - Üç"]);
        assert_eq!((t.at(5), t.jump(0, true)), (None, None));
        let t = parse("1. A - a\n2. B - b\n3. C - c\n4. D - d\n5 yıldır buradayız", HOUR).unwrap();
        assert_eq!(t.items.len(), 4);
        assert!(parse("Ada - Bir çok güzel\nBora - İki\nCan - Üç", HOUR).is_none());
    }

    #[test]
    fn where_am_i_and_jumps() {
        let t = parse("0:30 A - a\n5:00 B - b\n9:00 C - c", HOUR).unwrap();
        assert_eq!((t.at(0), t.at(30_000), t.at(400_000)), (None, Some(0), Some(1)));
        assert_eq!(t.jump(0, true), Some(30_000));
        assert_eq!(t.jump(300_000, true), Some(540_000));
        assert_eq!(t.jump(540_000, true), None);
        // bölümün içindeyken önce kendi başına, başındayken öncekine
        assert_eq!(t.jump(320_000, false), Some(300_000));
        assert_eq!(t.jump(301_000, false), Some(30_000));
        assert_eq!(t.jump(30_500, false), None);
    }

    #[test]
    fn lists_in_comments() {
        let c = [
            "çok iyi 3:20",
            "0:00 A - a\n4:00 B - b\n8:00 C - c",
            "0:00 A - a 4:00 B - b 8:00 C - c 12:00 D - d teşekkürler",
        ];
        let (i, t) = from_comments(c.into_iter(), HOUR).unwrap();
        assert_eq!((i, t.items.len()), (2, 4));
        assert!(from_comments(["selam", "1:00 burası"].into_iter(), HOUR).is_none());
    }

    #[test]
    fn unknown_tracks() {
        assert!(is_unknown("ID - ID") && is_unknown("ID") && is_unknown("Intro"));
        assert!(!is_unknown("Idris - Kid") && !is_unknown("Ada - ID"));
    }
}
