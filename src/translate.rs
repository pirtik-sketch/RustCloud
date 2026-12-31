//! Rust, translate.rs, söz satırlarının çevirisi — Google Çeviri'nin anahtarsız uç noktası. Yalnızca kullanıcı çeviriyi
//! açınca istek gider; yinelenen satırlar bir kez gönderilir, sonuç sözlerle birlikte diskte saklanır (lyrics.rs).

use crate::lyrics::norm;
use crate::sc::{Res, Sc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const API: &str =
    "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&dt=t&ie=UTF-8&oe=UTF-8&tl=";
/// Bir istekte gönderilen en fazla harf
const CHUNK: usize = 1600;

/// Bir sözün bir dile çevirisi
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Translated {
    /// hangi satırların, hangi dile (bkz. `key`)
    pub of: u64,
    /// sözün kendi dili
    pub from: String,
    /// satır satır çeviri; gerekmeyen satır boş. Söz zaten o dildeyse liste boş.
    pub lines: Vec<String>,
}

/// Satırların ve hedef dilin imzası: söz değişince eski çeviri kullanılmaz
pub fn key<'a>(lines: impl Iterator<Item = &'a str>, to: &str) -> u64 {
    let mut h = DefaultHasher::new();
    to.hash(&mut h);
    for l in lines {
        l.hash(&mut h);
    }
    h.finish() | 1
}

/// Satırları `to` diline ("tr", "en") çevir
pub fn run(sc: &Sc, lines: &[String], to: &str) -> Res<Translated> {
    let send = distinct(lines);
    let mut out: Vec<(&str, String)> = Vec::with_capacity(send.len());
    let mut from = String::new();
    for part in chunks(&send) {
        let v = sc.post_form(&format!("{API}{to}"), &[("q", &part.join("\n"))])?;
        let (lang, done) = read(&v, part.len())
            .ok_or_else(|| t!("çeviri yanıtı anlaşılmadı", "couldn't read the translation").to_owned())?;
        if from.is_empty() {
            from = lang;
        }
        out.extend(part.iter().copied().zip(done));
    }
    let same = from.split('-').next() == Some(to);
    Ok(Translated {
        of: key(lines.iter().map(String::as_str), to),
        lines: if same { Vec::new() } else { spread(lines, &out) },
        from,
    })
}

/// Gönderilecek satırlar: her biri bir kez, harfsizler ("♪", "...") hariç
fn distinct(lines: &[String]) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for l in lines.iter().map(|l| l.trim()) {
        if l.chars().any(char::is_alphabetic) && !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

/// Satırları istek boyuna göre öbekle
fn chunks<'a>(lines: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    let mut size = 0;
    for l in lines {
        let n = l.chars().count() + 1;
        if out.is_empty() || size + n > CHUNK {
            out.push(Vec::new());
            size = 0;
        }
        size += n;
        if let Some(last) = out.last_mut() {
            last.push(l);
        }
    }
    out
}

/// Yanıt → (dil, `n` satırın çevirisi). Yanıt cümle cümle gelir: her parçada çeviri ve asıl metin var, satır sonları
/// ikisinde de durur; bir satır birkaç parçaya bölünmüş ya da birkaç satır tek parçada olabilir.
fn read(v: &Value, n: usize) -> Option<(String, Vec<String>)> {
    let mut out = vec![String::new(); n];
    let mut at = 0;
    for part in v[0].as_array()? {
        let (Some(done), Some(source)) = (part[0].as_str(), part[1].as_str()) else {
            continue; // okunuş gibi ek satırlar
        };
        let breaks = source.matches('\n').count();
        let pieces: Vec<&str> = match done.matches('\n').count() == breaks {
            true => done.split('\n').collect(),
            // satır sonları tutmuyor: hepsi ilk satıra
            false => vec![done],
        };
        for (k, piece) in pieces.iter().enumerate() {
            let line = out.get_mut(at + k)?;
            let piece = piece.trim();
            if !line.is_empty() && !piece.is_empty() {
                line.push(' ');
            }
            line.push_str(piece);
        }
        at += breaks;
    }
    let lang = v[2].as_str().unwrap_or_default().to_owned();
    (at < n && out.iter().any(|l| !l.is_empty())).then_some((lang, out))
}

/// Çevirileri yerlerine dağıt; aslıyla aynı kalan satır ("oh oh oh") boş bırakılır
fn spread(lines: &[String], done: &[(&str, String)]) -> Vec<String> {
    lines
        .iter()
        .map(|l| {
            let found = done.iter().find(|(s, _)| *s == l.trim()).map(|(_, t)| t);
            found.filter(|t| norm(t) != norm(l)).cloned().unwrap_or_default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn repeats_and_empty_lines_are_not_sent() {
        let l = list(&["Merhaba dünya", "", "♪", " Merhaba dünya ", "...", "Hoşça kal"]);
        assert_eq!(distinct(&l), ["Merhaba dünya", "Hoşça kal"]);
        let long = "x".repeat(700);
        let l = [long.as_str(), "a", long.as_str(), "b", long.as_str()];
        assert_eq!(chunks(&l).iter().map(Vec::len).collect::<Vec<_>>(), [4, 1]);
        assert!(chunks(&[]).is_empty());
    }

    #[test]
    fn answer_is_mapped_back_to_lines() {
        // iki satır iki parça; üçüncü satır iki cümle; dördüncüyle beşinci aynı parçada
        let v: Value = serde_json::from_str(
            r#"[[["Merhaba\n","Hello\n",null,null,10],["Hoşça kal\n","Goodbye\n",null,null,3],["Gel. ","Come. ",null,null,3],
            ["Gitme.\n","Don't go.\n",null,null,3],["bir\niki","one\ntwo",null,null,3],[null,null,"okunuş"]],null,"en",null]"#,
        )
        .unwrap();
        let (lang, l) = read(&v, 5).unwrap();
        assert_eq!(lang, "en");
        assert_eq!(l, ["Merhaba", "Hoşça kal", "Gel. Gitme.", "bir", "iki"]);
        // satır sonu yutulmuşsa sonraki satırlar kaymaz
        let v: Value =
            serde_json::from_str(r#"[[["bir iki\n","one\ntwo\n"],["üç","three"]],null,"en"]"#).unwrap();
        assert_eq!(read(&v, 3).unwrap().1, ["bir iki", "", "üç"]);
        assert!(read(&v, 2).is_none());
        assert!(read(&Value::Null, 2).is_none());
    }

    #[test]
    fn chorus_gets_its_translation_everywhere() {
        let l = list(&["Hello", "Oh oh oh", "", "Hello"]);
        let done = [
            ("Hello", "Merhaba".to_owned()),
            ("Oh oh oh", "Oh, oh, oh".to_owned()),
        ];
        assert_eq!(spread(&l, &done), ["Merhaba", "", "", "Merhaba"]);
        let k = |l: &[String], to| key(l.iter().map(String::as_str), to);
        assert_ne!(k(&l, "tr"), k(&l, "en"));
        assert_ne!(k(&l, "tr"), k(&l[..3], "tr"));
    }
}
