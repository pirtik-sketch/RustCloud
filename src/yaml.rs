//! Rust, yaml.rs, küçük YAML okuyucu — LRCLIB'in kelime zamanlı "lyricsfile" biçimine yetecek kadar: iç içe eşlem ve
//! listeler, düz ve tırnaklı yazılar (satırlara bölünmüş olanlar da), `|` ve `>` blokları, kısa `{}` / `[]` yazımı.
//! Çapa, takma ad ve etiket desteklenmez: öyle bir dosya "okunamadı" sayılır.

use serde_json::{Map, Number, Value};
use std::iter::Peekable;
use std::str::Chars;

const MAX_BYTES: usize = 1024 * 1024;
const MAX_DEPTH: usize = 24;

pub fn parse(text: &str) -> Option<Value> {
    if text.len() > MAX_BYTES {
        return None;
    }
    let text = text.trim_start_matches('\u{feff}');
    let lines = text
        .strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .map(|raw| {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            let text = raw.trim_start_matches(' ');
            Line {
                indent: raw.len() - text.len(),
                text,
                raw,
            }
        })
        .filter(|l| !(l.indent == 0 && (l.text == "---" || l.text == "...")))
        .collect();
    let mut p = Parser { lines, at: 0 };
    let v = p.block(0, 0)?;
    p.skip_blank();
    (p.at == p.lines.len()).then_some(v)
}

#[derive(Clone, Copy)]
struct Line<'a> {
    indent: usize,
    text: &'a str,
    raw: &'a str,
}

struct Parser<'a> {
    lines: Vec<Line<'a>>,
    at: usize,
}

impl<'a> Parser<'a> {
    fn skip_blank(&mut self) {
        while let Some(l) = self.lines.get(self.at) {
            if !l.text.trim().is_empty() && !l.text.starts_with('#') {
                return;
            }
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<Line<'a>> {
        self.skip_blank();
        self.lines.get(self.at).copied()
    }

    /// En az `min` girintili sıradaki değer; daha soldaysa boş
    fn block(&mut self, min: usize, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        let Some(l) = self.peek().filter(|l| l.indent >= min) else {
            return Some(Value::Null);
        };
        if is_item(l.text) {
            self.list(l.indent, depth)
        } else if split_key(l.text).is_some() {
            self.map(l.indent, depth)
        } else {
            self.inline(l.text, min.max(1) - 1, depth)
        }
    }

    fn list(&mut self, indent: usize, depth: usize) -> Option<Value> {
        let mut out = Vec::new();
        while let Some(l) = self.peek().filter(|l| l.indent == indent && is_item(l.text)) {
            let rest = l.text[1..].trim_start();
            if rest.is_empty() || rest.starts_with('#') {
                self.at += 1;
            } else {
                // "- ad: değer": öğe, tireden sonraki yerden başlayan bir blok gibi okunur
                let line = &mut self.lines[self.at];
                line.indent += l.text.len() - rest.len();
                line.text = rest;
            }
            out.push(self.block(indent + 1, depth + 1)?);
        }
        Some(Value::Array(out))
    }

    fn map(&mut self, indent: usize, depth: usize) -> Option<Value> {
        let mut out = Map::new();
        while let Some(l) = self.peek().filter(|l| l.indent == indent && !is_item(l.text)) {
            let (key, rest) = split_key(l.text)?;
            let value = if rest.is_empty() || rest.starts_with('#') {
                self.at += 1;
                match self.peek() {
                    // liste, sahibi olan adla aynı girintide de yazılabilir
                    Some(n) if n.indent == indent && is_item(n.text) => self.list(indent, depth + 1)?,
                    _ => self.block(indent + 1, depth + 1)?,
                }
            } else if rest.starts_with(['|', '>']) {
                self.at += 1;
                self.literal(rest, indent)?
            } else {
                self.inline(rest, indent, depth)?
            };
            out.insert(key, value);
        }
        Some(Value::Object(out))
    }

    /// Aynı satırda başlayan değer; tırnaklı, kısa ya da düz yazı sonraki satırlara taşabilir
    fn inline(&mut self, first: &'a str, indent: usize, depth: usize) -> Option<Value> {
        match first.chars().next()? {
            '"' | '\'' => {
                let mut text = first.to_owned();
                loop {
                    self.at += 1;
                    if let Some((v, rest)) = quoted(&text) {
                        return only_comment(rest).then_some(Value::String(v));
                    }
                    let l = self.lines.get(self.at)?;
                    text.push('\n');
                    text.push_str(l.raw);
                }
            }
            '{' | '[' => {
                let mut text = first.to_owned();
                loop {
                    self.at += 1;
                    let mut it = text.chars().peekable();
                    match flow(&mut it, depth) {
                        Flow::Done(v) => return only_comment(&it.collect::<String>()).then_some(v),
                        Flow::Bad => return None,
                        Flow::Short => {
                            let l = self.lines.get(self.at)?;
                            text.push('\n');
                            text.push_str(l.raw);
                        }
                    }
                }
            }
            '&' | '*' | '!' | '%' | '@' | '`' => None,
            _ => {
                let mut text = no_comment(first).to_owned();
                self.at += 1;
                while let Some(l) = self.lines.get(self.at) {
                    if l.indent <= indent || l.text.trim().is_empty() || l.text.starts_with('#') {
                        break;
                    }
                    if split_key(l.text).is_some() {
                        return None; // düz yazının içinde "ad: değer" olamaz
                    }
                    text.push(' ');
                    text.push_str(no_comment(l.text));
                    self.at += 1;
                }
                Some(scalar(&text))
            }
        }
    }

    /// `|` satırları olduğu gibi, `>` satırları birleştirerek verir; `-` sondaki boş satırları atar, `+` tutar
    fn literal(&mut self, head: &str, indent: usize) -> Option<Value> {
        let fold = head.starts_with('>');
        let marks = no_comment(&head[1..]);
        let own = marks.chars().find_map(|c| c.to_digit(10)).map(|d| d as usize);
        let mut lines: Vec<&str> = Vec::new();
        let mut cut = own.map(|d| indent + d);
        while let Some(l) = self.lines.get(self.at) {
            let blank = l.raw.trim().is_empty();
            if !blank && l.indent <= indent {
                break;
            }
            if !blank && cut.is_none() {
                cut = Some(l.indent);
            }
            lines.push(match cut {
                Some(n) if !blank => l.raw.get(n..).unwrap_or(l.text),
                _ => "",
            });
            self.at += 1;
        }
        let keep = lines.iter().rposition(|l| !l.is_empty()).map_or(0, |i| i + 1);
        let tail = lines.len() - keep;
        let mut out = String::new();
        for (i, l) in lines[..keep].iter().enumerate() {
            if i > 0 {
                out.push(if fold && !l.is_empty() && !lines[i - 1].is_empty() {
                    ' '
                } else {
                    '\n'
                });
            }
            out.push_str(l);
        }
        match marks.contains('+') {
            true if keep > 0 => out.push_str(&"\n".repeat(tail + 1)),
            false if !marks.contains('-') && keep > 0 => out.push('\n'),
            _ => {}
        }
        Some(Value::String(out))
    }
}

fn is_item(t: &str) -> bool {
    t == "-" || t.starts_with("- ")
}

fn only_comment(rest: &str) -> bool {
    let r = rest.trim_start();
    r.is_empty() || r.starts_with('#')
}

/// Düz yazının ardındaki açıklama atılır ("a # b" → "a")
fn no_comment(t: &str) -> &str {
    let end = t.find(" #").unwrap_or(t.len());
    t[..end].trim()
}

/// "ad: değer" → (ad, değer)
fn split_key(t: &str) -> Option<(String, &str)> {
    if t.starts_with(['"', '\'']) {
        let (k, rest) = quoted(t)?;
        let rest = rest.trim_start().strip_prefix(':')?;
        return (rest.is_empty() || rest.starts_with(' ')).then(|| (k, rest.trim()));
    }
    if t.starts_with(['{', '[', '#']) {
        return None;
    }
    let at = match t.find(": ") {
        Some(i) => i,
        None => t.trim_end().strip_suffix(':')?.len(),
    };
    Some((t[..at].trim_end().to_owned(), t[at + 1..].trim()))
}

/// Baştaki tırnaklı yazı → (içi, gerisi); kapanmıyorsa None. Satır sonları boşluğa, boş satırlar satır sonuna döner.
fn quoted(t: &str) -> Option<(String, &str)> {
    let mark = t.chars().next()?;
    let mut out = String::new();
    let mut it = t.char_indices().skip(1).peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '\'' if mark == '\'' => {
                if it.next_if(|n| n.1 == '\'').is_some() {
                    out.push('\'');
                } else {
                    return Some((out, &t[i + 1..]));
                }
            }
            '"' if mark == '"' => return Some((out, &t[i + 1..])),
            '\\' if mark == '"' => {
                let (_, e) = it.next()?;
                let mut code = |n: usize| {
                    let hex: String = (0..n).filter_map(|_| it.next().map(|x| x.1)).collect();
                    u32::from_str_radix(&hex, 16).ok()
                };
                match e {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '0' => out.push('\0'),
                    'e' => out.push('\u{1b}'),
                    'N' => out.push('\u{85}'),
                    '_' => out.push('\u{a0}'),
                    'x' => out.push(char::from_u32(code(2)?)?),
                    'U' => out.push(char::from_u32(code(8)?)?),
                    'u' => {
                        let hi = code(4)?;
                        out.push(match char::from_u32(hi) {
                            Some(c) => c,
                            // iki parçalı yazılmış karakter (emoji)
                            None => {
                                it.next_if(|n| n.1 == '\\')?;
                                it.next_if(|n| n.1 == 'u')?;
                                let hex: String = (0..4).filter_map(|_| it.next().map(|x| x.1)).collect();
                                let lo = u32::from_str_radix(&hex, 16).ok()?;
                                let hi = hi.checked_sub(0xD800)?;
                                char::from_u32(0x10000 + (hi << 10) + lo.checked_sub(0xDC00)?)?
                            }
                        });
                    }
                    // satır sonu kaçırılmış: araya boşluk girmez
                    '\n' => while it.next_if(|n| n.1 == ' ' || n.1 == '\t').is_some() {},
                    other => out.push(other),
                }
            }
            '\n' => {
                out.truncate(out.trim_end_matches([' ', '\t']).len());
                let mut blank = 0;
                while let Some((_, w)) = it.next_if(|n| matches!(n.1, ' ' | '\t' | '\n')) {
                    blank += (w == '\n') as usize;
                }
                match blank {
                    0 => out.push(' '),
                    n => out.push_str(&"\n".repeat(n)),
                }
            }
            c => out.push(c),
        }
    }
    None
}

/// Düz yazı: sayı, evet/hayır, boş ya da metin
fn scalar(t: &str) -> Value {
    match t {
        "" | "~" | "null" | "Null" | "NULL" => return Value::Null,
        "true" | "True" | "TRUE" => return Value::Bool(true),
        "false" | "False" | "FALSE" => return Value::Bool(false),
        _ => {}
    }
    let numeric = t.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'));
    if numeric {
        if let Ok(n) = t.parse::<i64>() {
            return Value::from(n);
        }
        if let Some(n) = t.parse::<f64>().ok().and_then(Number::from_f64) {
            return Value::Number(n);
        }
    }
    Value::String(t.to_owned())
}

enum Flow {
    Done(Value),
    /// yazı bitti, değer sonraki satırda sürüyor
    Short,
    Bad,
}

/// Kısa yazım: `[a, "b"]`, `{ad: değer}`
fn flow(it: &mut Peekable<Chars>, depth: usize) -> Flow {
    if depth > MAX_DEPTH {
        return Flow::Bad;
    }
    let space = |it: &mut Peekable<Chars>| while it.next_if(|c| c.is_whitespace()).is_some() {};
    space(it);
    let Some(&c) = it.peek() else { return Flow::Short };
    match c {
        '[' | '{' => {
            it.next();
            let close = if c == '[' { ']' } else { '}' };
            let (mut list, mut map) = (Vec::new(), Map::new());
            loop {
                space(it);
                match it.peek() {
                    None => return Flow::Short,
                    Some(&x) if x == close => {
                        it.next();
                        return Flow::Done(if c == '[' {
                            Value::Array(list)
                        } else {
                            Value::Object(map)
                        });
                    }
                    Some(',') => {
                        it.next();
                        continue;
                    }
                    _ => {}
                }
                let v = match flow(it, depth + 1) {
                    Flow::Done(v) => v,
                    other => return other,
                };
                if c == '[' {
                    list.push(v);
                    continue;
                }
                let key = match v {
                    Value::String(s) => s,
                    v => v.to_string(),
                };
                space(it);
                match it.peek() {
                    None => return Flow::Short,
                    Some(':') => it.next(),
                    _ => return Flow::Bad,
                };
                space(it);
                let v = match it.peek() {
                    Some(',' | '}') => Value::Null,
                    _ => match flow(it, depth + 1) {
                        Flow::Done(v) => v,
                        other => return other,
                    },
                };
                map.insert(key, v);
            }
        }
        '"' | '\'' => {
            let rest: String = it.clone().collect();
            let Some((v, after)) = quoted(&rest) else {
                return Flow::Short;
            };
            let used = rest[..rest.len() - after.len()].chars().count();
            it.nth(used - 1);
            Flow::Done(Value::String(v))
        }
        ']' | '}' | '&' | '*' | '!' => Flow::Bad,
        _ => {
            let mut t = String::new();
            while let Some(&x) = it.peek() {
                let ends = matches!(x, ',' | ']' | '}' | '[' | '{');
                let colon = x == ':' && it.clone().nth(1).map_or(true, char::is_whitespace);
                if ends || colon {
                    // satırlara bölünmüş düz yazı
                    let parts: Vec<&str> = t.trim().split('\n').map(str::trim).collect();
                    return Flow::Done(scalar(&parts.join(" ")));
                }
                t.push(x);
                it.next();
            }
            Flow::Short
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_what_lrclib_writes() {
        let v = parse(
            "version: '1.0'\nmetadata:\n  title: 'It''s a \"test\"'\n  artist: Biri # açıklama\n  duration_ms: 245000\n  \
             instrumental: false\n\nlines:\n  - text: \"İlk satır\"\n    start_ms: 12000\n    words:\n      - text: 'İlk '\n        \
             start_ms: 12000\n        end_ms: 12400\n      - text: \"satır\"\n        start_ms: 12500\n  - text: ''\n    \
             start_ms: 15000\n    words: []\nplain: |\n  [Nakarat]\n    girintili\n\n  son\n",
        )
        .unwrap();
        assert_eq!(v["version"], json!("1.0"));
        assert_eq!(v["metadata"]["title"], json!("It's a \"test\""));
        assert_eq!(v["metadata"]["artist"], json!("Biri"));
        assert_eq!(v["metadata"]["duration_ms"], json!(245_000));
        assert_eq!(v["metadata"]["instrumental"], json!(false));
        assert_eq!(v["lines"][0]["words"][0]["text"], json!("İlk "));
        assert_eq!(v["lines"][0]["words"][1]["start_ms"], json!(12_500));
        assert_eq!(
            v["lines"][1],
            json!({"text": "", "start_ms": 15_000, "words": []})
        );
        assert_eq!(v["plain"], json!("[Nakarat]\n  girintili\n\nson\n"));
    }

    #[test]
    fn lists_at_the_same_indent_and_folded_text() {
        // serde_yaml listeyi adın hizasına yazar; öbür yazıcı 80 sütunu aşan metni böler
        let v = parse(
            "lines:\n- text: uzun uzun uzun\n    bir satır\n  start_ms: 5\n- text: \"kaçırılmış \\\n    satır sonu ve\n    \
             bölünmüş\\u0131\"\n  start_ms: 9\nson: 'tek\n\n  tırnak'\n",
        )
        .unwrap();
        assert_eq!(
            v["lines"][0],
            json!({"text": "uzun uzun uzun bir satır", "start_ms": 5})
        );
        assert_eq!(v["lines"][1]["text"], json!("kaçırılmış satır sonu ve bölünmüşı"));
        assert_eq!(v["son"], json!("tek\ntırnak"));
    }

    #[test]
    fn flow_style_blocks_and_emoji() {
        let v = parse(
            "words:\n  - {text: \"a, b \", start_ms: 1, end_ms: 2}\n  - { text: 'c: d', start_ms: 3 }\n  - [1, 2.5, [x],\n    \
             null, true]\nfold: >-\n  bir\n  iki\n\n  üç\nkeep: |+\n  a\n\nemoji: \"\\ud83d\\ude00\"\nboş:\nson: ~\n",
        )
        .unwrap();
        assert_eq!(
            v["words"][0],
            json!({"text": "a, b ", "start_ms": 1, "end_ms": 2})
        );
        assert_eq!(v["words"][1], json!({"text": "c: d", "start_ms": 3}));
        assert_eq!(v["words"][2], json!([1, 2.5, ["x"], null, true]));
        assert_eq!(v["fold"], json!("bir iki\n\nüç"));
        assert_eq!(v["keep"], json!("a\n\n"));
        assert_eq!(v["emoji"], json!("😀"));
        assert_eq!((&v["boş"], &v["son"]), (&Value::Null, &Value::Null));
    }

    #[test]
    fn broken_or_unsupported_files_are_refused_not_crashed() {
        for bad in [
            "a: *b",
            "a: &x 1",
            "a: !!str 1",
            "a: \"kapanmadı",
            "a: [1, 2",
            "a: 'x' y",
            "a: 1\n   b: 2",
            "\"\\ud800\"",
            "\"\\",
            "- - - - - - - - - - - - - - - - - - - - - - - - - - - - - x",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(parse("").unwrap(), Value::Null);
        assert_eq!(parse("  \n# yalnızca açıklama\n").unwrap(), Value::Null);
        assert_eq!(parse("düz").unwrap(), json!("düz"));
        // her kesikte ya okunur ya reddedilir
        let whole = "a:\n  - {b: \"ç\\u00fc\", c: [1]}\n  - |-\n    x\nd: 'e'\n";
        for i in (0..whole.len()).filter(|i| whole.is_char_boundary(*i)) {
            let _ = parse(&whole[..i]);
        }
    }
}
