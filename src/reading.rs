//! Rust, reading.rs, yabancı harfli sözlerin Latin harfleriyle okunuşu — Korece (Gözden Geçirilmiş çeviriyazı ve
//! başlıca ses uyumları), Kiril, Yunan ve kana. Kanji sözlük ister: geçtiği satır okunmaz.

use std::iter::Peekable;
use std::str::Chars;

/// Satırların okunuşu; gerekmeyen satır boş, hiçbirinde gerekmiyorsa liste boş.
/// `tr`: Kiril ve Yunan harfleri Türkçe okunuşa göre yazılsın (ш → ş)
pub fn lines<'a>(text: impl Iterator<Item = &'a str> + Clone, tr: bool) -> Vec<String> {
    let count = |f: fn(char) -> bool| text.clone().filter(|l| l.chars().any(f)).count();
    let (kana, kanji) = (count(is_kana), count(is_kanji));
    let way = Way {
        tr,
        ukrainian: count(|c| "іїєґІЇЄҐ".contains(c)) > 0,
        // çoğu satırı kanjili şarkıda tek tük satırın okunuşu göz yorar
        kana: kanji * 5 <= kana,
    };
    let out: Vec<String> = text.map(|l| way.read(l).unwrap_or_default()).collect();
    if out.iter().all(String::is_empty) {
        Vec::new()
    } else {
        out
    }
}

struct Way {
    tr: bool,
    ukrainian: bool,
    kana: bool,
}

fn is_hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn is_kana(c: char) -> bool {
    ('ぁ'..='ヶ').contains(&c) || c == 'ー'
}

fn is_kanji(c: char) -> bool {
    ('一'..='鿿').contains(&c) || ('㐀'..='䶿').contains(&c) || c == '々'
}

fn is_cyrillic(c: char) -> bool {
    ('Ѐ'..='ӿ').contains(&c)
}

fn is_greek(c: char) -> bool {
    ('Ά'..='ώ').contains(&c)
}

impl Way {
    fn read(&self, line: &str) -> Option<String> {
        let foreign =
            |c| is_hangul(c) || is_cyrillic(c) || is_greek(c) || (self.kana && is_kana(c) && c != 'ー');
        if !line.chars().any(foreign) || line.chars().any(is_kanji) {
            return None;
        }
        let mut out = String::new();
        let mut it = line.chars().peekable();
        while let Some(&c) = it.peek() {
            if is_hangul(c) {
                hangul(&mut it, &mut out);
            } else if is_greek(c) {
                self.greek(&mut it, &mut out);
            } else if is_kana(c) {
                kana(&mut it, &mut out);
            } else {
                it.next();
                match self.cyrillic(c, &out) {
                    Some(s) => push(&mut out, s, c.is_uppercase(), self.tr),
                    None => {
                        out.push(plain(c));
                        if "、。".contains(c) {
                            out.push(' ');
                        }
                    }
                }
            }
        }
        let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
        Some(out)
    }

    fn cyrillic(&self, c: char, before: &str) -> Option<&'static str> {
        let tr = |a, b| if self.tr { a } else { b };
        // е kelime başında ve ünlüden sonra "ye" okunur
        let open = before
            .chars()
            .last()
            .map_or(true, |l| !l.is_alphabetic() || "aeiouıy".contains(l));
        Some(match c.to_lowercase().next()? {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' if self.ukrainian => "h",
            'г' | 'ґ' => "g",
            'д' => "d",
            'е' if open && !self.ukrainian => "ye",
            'е' | 'э' => "e",
            // щёки → şçoki
            'ё' if ["j", "ş", "ç", "zh", "sh", "ch"]
                .iter()
                .any(|h| before.ends_with(h)) =>
            {
                "o"
            }
            'ё' => "yo",
            'є' => "ye",
            'ж' => tr("j", "zh"),
            'з' | 'ѕ' => "z",
            'и' if self.ukrainian => tr("ı", "y"),
            'и' | 'і' => "i",
            'ї' => "yi",
            'й' | 'ј' => "y",
            'к' => "k",
            'л' => "l",
            'љ' => "ly",
            'м' => "m",
            'н' => "n",
            'њ' => "ny",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'ћ' => tr("ç", "ch"),
            'ђ' | 'џ' => tr("c", "dj"),
            'у' => "u",
            'ў' => "w",
            'ф' => "f",
            'х' => tr("h", "kh"),
            'ц' => "ts",
            'ч' => tr("ç", "ch"),
            'ш' => tr("ş", "sh"),
            'щ' => tr("şç", "shch"),
            'ы' => tr("ı", "y"),
            'ю' => "yu",
            'я' => "ya",
            'ъ' | 'ь' => "",
            _ => return None,
        })
    }

    fn greek(&self, it: &mut Peekable<Chars>, out: &mut String) {
        let Some(c) = it.next() else { return };
        let start = !out.chars().last().is_some_and(char::is_alphabetic);
        let (a, stress) = bare(c);
        let next = it.peek().map(|n| bare(*n).0).unwrap_or(' ');
        let tr = |a: &'static str, b: &'static str| if self.tr { a } else { b };
        // ikili sesler; vurgu ilk harfteyse ayrı okunurlar
        let pair = match (a, next) {
            _ if stress && "αεου".contains(a) => None,
            ('ο', 'υ') => Some(tr("u", "ou")),
            ('α', 'ι') => Some("e"),
            ('ε', 'ι') | ('ο', 'ι') | ('υ', 'ι') => Some("i"),
            ('μ', 'π') => Some(if start { "b" } else { "mb" }),
            ('ν', 'τ') => Some(if start { "d" } else { "nd" }),
            ('γ', 'κ') => Some(if start { "g" } else { "ng" }),
            ('γ', 'γ') => Some("ng"),
            ('τ', 'ζ') => Some(tr("c", "tz")),
            ('α', 'υ') | ('ε', 'υ') => {
                it.next();
                let hard = it.peek().map_or(true, |n| {
                    let n = bare(*n).0;
                    !is_greek(n) || "θκξπστφχψ".contains(n)
                });
                let s = match (a, hard) {
                    ('α', true) => "af",
                    ('α', false) => "av",
                    (_, true) => "ef",
                    _ => "ev",
                };
                return push(out, s, c.is_uppercase(), self.tr);
            }
            _ => None,
        };
        if let Some(s) = pair {
            it.next();
            return push(out, s, c.is_uppercase(), self.tr);
        }
        let s = match a {
            'α' => "a",
            'β' => "v",
            'γ' if "ειηυ".contains(next) => "y",
            'γ' => "g",
            'δ' => "d",
            'ε' => "e",
            'ζ' => "z",
            'η' | 'ι' | 'υ' => "i",
            'θ' => "th",
            'κ' => "k",
            'λ' => "l",
            'μ' => "m",
            'ν' => "n",
            'ξ' => tr("ks", "x"),
            'ο' | 'ω' => "o",
            'π' => "p",
            'ρ' => "r",
            'σ' | 'ς' => "s",
            'τ' => "t",
            'φ' => "f",
            'χ' => tr("h", "ch"),
            'ψ' => "ps",
            _ => return out.push(c),
        };
        push(out, s, c.is_uppercase(), self.tr);
    }
}

/// Büyük harfle başlayan sesin yalnızca ilk harfi büyür
fn push(out: &mut String, s: &str, upper: bool, tr: bool) {
    let mut it = s.chars();
    match it.next() {
        Some('i') if upper && tr => out.push('İ'),
        Some(f) if upper => out.extend(f.to_uppercase()),
        Some(f) => out.push(f),
        None => {}
    }
    out.push_str(it.as_str());
}

/// Yunan harfinin vurgusuz küçük hâli ve vurgulu olup olmadığı
fn bare(c: char) -> (char, bool) {
    let l = c.to_lowercase().next().unwrap_or(c);
    match l {
        'ά' => ('α', true),
        'έ' => ('ε', true),
        'ή' => ('η', true),
        'ί' => ('ι', true),
        'ό' => ('ο', true),
        'ύ' => ('υ', true),
        'ώ' => ('ω', true),
        l => (l, false),
    }
}

/// Doğu Asya noktalaması → düz
fn plain(c: char) -> char {
    match c {
        '\u{3000}' => ' ',
        '、' => ',',
        '。' => '.',
        '「' | '」' | '『' | '』' => '"',
        '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        c => c,
    }
}

// ---------------------------------------------------------------- Korece

const LEAD: [&str; 19] = [
    "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h",
];
const VOWEL: [&str; 21] = [
    "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi",
    "yu", "eu", "ui", "i",
];
/// Hece sonu ünsüzün kapalı sesi
const TAIL: [&str; 28] = [
    "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p", "p", "t", "t",
    "ng", "t", "t", "k", "t", "p", "t",
];
/// Ünlüyle başlayan heceden önce hece sonu: sonraki heceye geçer
const LINK: [&str; 28] = [
    "", "g", "kk", "ks", "n", "nj", "n", "d", "r", "lg", "lm", "lb", "ls", "lt", "lp", "r", "m", "b", "ps",
    "s", "ss", "ng", "j", "ch", "k", "t", "p", "",
];
const I: usize = 20;

/// (baş, orta, son)
fn split(c: char) -> (usize, usize, usize) {
    let n = c as usize - '가' as usize;
    (n / 588, n / 28 % 21, n % 28)
}

/// Bir Hangul kelimesi
fn hangul(it: &mut Peekable<Chars>, out: &mut String) {
    let mut word = Vec::new();
    while let Some(c) = it.next_if(|c| is_hangul(*c)) {
        word.push(split(c));
    }
    let mut lead = LEAD[word[0].0];
    for (k, &(_, v, t)) in word.iter().enumerate() {
        out.push_str(lead);
        out.push_str(VOWEL[v]);
        let Some(&(l, nv, _)) = word.get(k + 1) else {
            out.push_str(TAIL[t]);
            return;
        };
        let (tail, next) = meet(t, l, nv == I);
        out.push_str(tail);
        lead = next;
    }
}

/// Hece sonu `t` ile sonraki hecenin başı `l` yan yana gelince → (son, baş). `i`: sonraki ünlü "i"
fn meet(t: usize, l: usize, i: bool) -> (&'static str, &'static str) {
    const N: usize = 2;
    const R: usize = 5;
    const M: usize = 6;
    const NONE: usize = 11;
    const H: usize = 18;
    let tail = TAIL[t];
    match (t, l) {
        (0, _) => ("", LEAD[l]),
        // damaksıllaşma: 같이 → gachi, 해돋이 → haedoji, 굳히다 → guchida
        (7, NONE) if i => ("j", ""),
        (25, NONE) if i => ("ch", ""),
        (13, NONE) if i => ("lch", ""),
        (7 | 25, H) if i => ("", "ch"),
        (_, NONE) => (LINK[t], ""),
        // ㅎ ile soluklu okunanlar: 좋고 → joko, 많다 → manta, 놓지 → nochi
        (6 | 15 | 27, 0 | 3 | 12 | 9) => {
            let tail = ["", "n", "l"][[27, 6, 15].iter().position(|x| *x == t).unwrap_or(0)];
            let lead = match l {
                0 => "k",
                3 => "t",
                12 => "ch",
                _ => "ss",
            };
            (tail, lead)
        }
        (22, H) => ("", "ch"),
        (7, H) => ("", "t"),
        // genizleşme ve akıcılaşma: 한국말 → hangungmal, 신라 → silla, 독립 → dongnip
        (_, N | M | R) => {
            let nose = match tail {
                "k" => "ng",
                "t" => "n",
                "p" => "m",
                s => s,
            };
            match (tail, l) {
                ("l", N | R) | ("n", R) => ("l", "l"),
                (_, R) => (nose, "n"),
                _ => (nose, LEAD[l]),
            }
        }
        _ => (tail, LEAD[l]),
    }
}

// ---------------------------------------------------------------- kana

const KANA: &str = "あa いi うu えe おo かka きki くku けke こko がga ぎgi ぐgu げge ごgo さsa しshi すsu せse そso \
ざza じji ずzu ぜze ぞzo たta ちchi つtsu てte とto だda ぢji づzu でde どdo なna にni ぬnu ねne のno はha ひhi ふfu へhe \
ほho ばba びbi ぶbu べbe ぼbo ぱpa ぴpi ぷpu ぺpe ぽpo まma みmi むmu めme もmo やya ゆyu よyo らra りri るru れre ろro \
わwa ゐi ゑe をo んn ゔvu";

/// Bir kana dizisi: っ sonraki ünsüzü ikiler, küçük ゃゅょ öncekine bağlanır, ー ünlüyü uzatır
fn kana(it: &mut Peekable<Chars>, out: &mut String) {
    let mut double = false;
    while let Some(c) = it.next_if(|c| is_kana(*c)) {
        // katakana → hiragana
        let c = match c {
            'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            c => c,
        };
        if c == 'ー' {
            if let Some(v) = out.chars().last().filter(|v| "aeiou".contains(*v)) {
                out.push(v);
            }
            continue;
        }
        if c == 'っ' {
            double = true;
            continue;
        }
        // küçük harf: ki + ゃ → kya, shi + ゅ → shu, fu + ぁ → fa
        if let Some(k) = "ゃゅょぁぃぅぇぉ".chars().position(|s| s == c) {
            let v = ["a", "u", "o", "a", "i", "u", "e", "o"][k];
            let hiss = ["sh", "ch", "j"].iter().any(|s| {
                out.strip_suffix('i')
                    .is_some_and(|b| b.ends_with(s) && !b.is_empty())
            });
            let joined = out.ends_with(['i', 'u', 'e', 'o']) && (k < 3 || !out.ends_with(' '));
            if joined {
                out.pop();
                if k < 3 && !hiss {
                    out.push('y');
                }
            } else if k < 3 {
                out.push('y');
            }
            out.push_str(v);
            continue;
        }
        let Some(s) = KANA.split(' ').find_map(|e| e.strip_prefix(c)) else {
            out.push(c);
            continue;
        };
        if std::mem::take(&mut double) {
            // っち → tchi
            out.push(if s.starts_with("ch") {
                't'
            } else {
                s.chars().next().unwrap_or('t')
            });
        }
        out.push_str(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(s: &str, tr: bool) -> String {
        lines(std::iter::once(s), tr).pop().unwrap_or_default()
    }

    #[test]
    fn korean() {
        for (k, want) in [
            ("사랑해", "saranghae"),
            ("한국말", "hangungmal"),
            ("독립", "dongnip"),
            ("신라", "silla"),
            ("왕십리", "wangsimni"),
            ("별내", "byeollae"),
            ("좋아", "joa"),
            ("좋고", "joko"),
            ("놓지", "nochi"),
            ("많이", "mani"),
            ("않는", "anneun"),
            ("같이", "gachi"),
            ("해돋이", "haedoji"),
            ("굳히다", "guchida"),
            ("없어", "eopseo"),
            ("읽어", "ilgeo"),
            ("잃어", "ireo"),
            ("값", "gap"),
            ("입니다", "imnida"),
            ("있습니다", "itseumnida"),
            ("안녕, 내 친구 (hey)", "annyeong, nae chingu (hey)"),
        ] {
            assert_eq!(read(k, true), want, "{k}");
        }
    }

    #[test]
    fn cyrillic_and_greek() {
        assert_eq!(
            read("Щёлк! Моё сердце, еще поёт", true),
            "Şçolk! Moyo serdtse, yeşçe poyot"
        );
        assert_eq!(read("Жизнь хороша, ты и я", false), "Zhizn khorosha, ty i ya");
        assert_eq!(read("Чому так гірко, їжак", true), "Çomu tak hirko, yijak");
        assert_eq!(read("Μ' αγαπάς; Ευχαριστώ", true), "M' agapas; Efharisto");
        assert_eq!(
            read("Το αγόρι μου, μπαίνει αύριο", true),
            "To agori mu, beni avrio"
        );
        assert_eq!(read("Γεια σου Άννα, άγγελε", false), "Yia sou Anna, angele");
    }

    #[test]
    fn kana_only_without_kanji() {
        assert_eq!(read("ありがとう", true), "arigatou");
        assert_eq!(read("ちょっと まって", true), "chotto matte");
        assert_eq!(read("キャット、パーティー！", true), "kyatto, paatii!");
        assert_eq!(read("しゅっぱつ ファイト", true), "shuppatsu faito");
        assert_eq!(read("愛してる", true), "");
        // çoğu satırı kanjili şarkıda kana satırı da okunmaz
        assert!(lines(["夜に駆ける", "さよなら", "君の名は"].into_iter(), true).is_empty());
    }

    #[test]
    fn latin_lyrics_need_nothing() {
        assert!(lines(["Işıl ışıl bir gece", "Déjà vu", ""].into_iter(), true).is_empty());
        assert_eq!(lines(["la la", "사랑"].into_iter(), true), ["", "sarang"]);
    }
}
