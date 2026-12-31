//! Rust, headphones.rs, kulaklık düzeltmeleri — AutoEq projesinin (MIT, Jaakko Pasanen) 6.000 kadar kulaklık için hazır
//! 10 bant ayarları. Bantları ve Q'su ekolayzerinkiyle aynıdır (eq.rs), olduğu gibi uygulanır.
//! assets/headphones.bin dosyasını assets/make_headphones.py üretir; ilk aramada açılır.

use crate::lyrics::norm;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

static DATA: &[u8] = include_bytes!("../assets/headphones.bin");

pub struct Model {
    pub name: String,
    /// ölçümü yapan
    pub source: &'static str,
    /// eq::BANDS_HZ sırasıyla, dB
    pub gains: [f32; 10],
    /// aramada karşılaştırılan, boşluksuz ad
    key: String,
}

/// Bir ses çıkışına takılı kulaklık. Kazançlar da saklanır: liste sonradan değişse bile ayar aynı kalır.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Phones {
    /// çıkışın adı; boş = henüz bilinmiyor
    pub device: String,
    pub name: String,
    pub source: String,
    pub gains: [f32; 10],
    pub on: bool,
}

pub fn all() -> &'static [Model] {
    static ALL: OnceLock<Vec<Model>> = OnceLock::new();
    ALL.get_or_init(|| read(DATA).unwrap_or_default())
}

fn read(data: &'static [u8]) -> Option<Vec<Model>> {
    let mut at = 0;
    let mut take = |n: usize| {
        let s = data.get(at..at + n)?;
        at += n;
        Some(s)
    };
    if take(4)? != b"KLK1" {
        return None;
    }
    let count = u16::from_le_bytes(take(2)?.try_into().ok()?);
    let mut sources = Vec::new();
    for _ in 0..take(1)?[0] {
        let n = take(1)?[0] as usize;
        sources.push(std::str::from_utf8(take(n)?).ok()?);
    }
    let mut out = Vec::with_capacity(count as usize);
    let mut name: Vec<u8> = Vec::new();
    for _ in 0..count {
        let head = take(2)?;
        name.truncate(head[0] as usize);
        name.extend_from_slice(take(head[1] as usize)?);
        let source = *sources.get(take(1)?[0] as usize)?;
        let raw = take(10)?;
        let text = String::from_utf8(name.clone()).ok()?;
        out.push(Model {
            key: key(&text),
            name: text,
            source,
            gains: std::array::from_fn(|i| raw[i] as i8 as f32 / 10.0),
        });
    }
    Some(out)
}

fn key(name: &str) -> String {
    norm(name).replace('ø', "o").replace(' ', "")
}

/// Bütün kelimeleri geçen kulaklıklar; en yakın ad başta
pub fn search(q: &str, max: usize) -> Vec<&'static Model> {
    let words: Vec<String> = norm(q).split(' ').map(key).filter(|w| !w.is_empty()).collect();
    let whole = words.concat();
    if whole.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u8, bool, usize, &Model)> = all()
        .iter()
        .filter(|m| words.iter().all(|w| m.key.contains(w.as_str())))
        .map(|m| {
            let far = match m.key.find(&whole) {
                Some(0) => 0,
                Some(_) => 1,
                None => 2,
            };
            // "(ANC on)" gibi hallerden önce kulaklığın kendisi
            (far, m.name.contains('('), m.key.len(), m)
        })
        .collect();
    found.sort_by_key(|(far, variant, len, _)| (*far, *variant, *len));
    found.into_iter().take(max).map(|f| f.3).collect()
}

/// Çıkış adlarında geçen, kulaklığı anlatmayan kelimeler
const PLAIN: [&str; 48] = [
    "headphones",
    "headphone",
    "headset",
    "earphone",
    "earphones",
    "earbuds",
    "speaker",
    "speakers",
    "stereo",
    "hands",
    "free",
    "handsfree",
    "ag",
    "audio",
    "ses",
    "digital",
    "dijital",
    "output",
    "device",
    "aygiti",
    "usb",
    "bluetooth",
    "wireless",
    "gaming",
    "kulaklik",
    "kulakligi",
    "hoparlor",
    "mikrofonlu",
    "realtek",
    "high",
    "definition",
    "nvidia",
    "amd",
    "intel",
    "display",
    "hdmi",
    "spdif",
    "optik",
    "game",
    "chat",
    "avrcp",
    "a2dp",
    "default",
    "sysdefault",
    "card",
    "pulse",
    "pipewire",
    "tm",
];

/// Takılı çıkışın adından kulaklığı tanımayı dene: "Kulaklık (WH-1000XM4 Stereo)" → Sony WH-1000XM4
pub fn guess(device: &str) -> Vec<&'static Model> {
    let inner = match (device.find('('), device.rfind(')')) {
        (Some(a), Some(b)) if b > a + 1 => &device[a + 1..b],
        _ => device,
    };
    // Windows ikinci takışta başına sayı koyar: "Kulaklık (2- Cloud II)"
    let inner = match inner.split_once("- ") {
        Some((n, rest)) if n.chars().all(|c| c.is_ascii_digit()) => rest,
        _ => inner,
    };
    let name = norm(inner);
    let words: Vec<&str> = name
        .split(' ')
        .filter(|w| !PLAIN.contains(w) && *w != "r")
        .collect();
    let telling = |w: &&&str| w.len() >= 4 || (w.len() >= 2 && w.chars().any(|c| c.is_ascii_digit()));
    if !words.iter().any(|w| telling(&w)) {
        return Vec::new();
    }
    search(&words.join(" "), 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(l: Vec<&'static Model>) -> Vec<&'static str> {
        l.iter().map(|m| m.name.as_str()).collect()
    }

    #[test]
    fn book_opens() {
        let l = all();
        assert!(l.len() > 6000, "{}", l.len());
        assert!(l.iter().all(|m| !m.name.is_empty() && !m.source.is_empty()));
        assert!(l.iter().all(|m| m.gains.iter().all(|g| g.abs() <= 12.0)));
        assert!(l.iter().all(|m| m.gains.iter().any(|g| *g != 0.0)));
        // dosyadaki bir kayıt, AutoEq'in kendi sonucuyla birebir
        let m = l.iter().find(|m| m.name == "Sennheiser HD 650").unwrap();
        assert_eq!(m.source, "oratory1990");
        assert_eq!(m.gains, [7.0, 2.6, -1.2, -2.2, 0.5, -1.0, 0.7, -1.2, 5.1, -3.6]);
        assert!(read(b"KLK1\x01\x00").is_none() && read(b"baska").is_none());
    }

    #[test]
    fn found_however_it_is_typed() {
        for q in ["WH-1000XM4", "wh1000xm4", "sony wh 1000 xm4", "xm4 sony wh"] {
            assert_eq!(names(search(q, 1)), ["Sony WH-1000XM4"], "{q}");
        }
        assert!(names(search("rode nth", 9)).contains(&"RØDE NTH-100"));
        // kulaklığın kendisi, "(ANC on)" gibi hallerinden önce
        let l = names(search("airpods pro 2", 30));
        assert!(!l[0].contains('(') && l.iter().any(|n| n.contains('(')), "{l:?}");
        assert!(search("böyle bir kulaklık yok", 5).is_empty());
        assert!(search("  ", 5).is_empty());
    }

    #[test]
    fn plugged_in_headphones_are_recognised() {
        let first = |d: &str| names(guess(d)).first().copied().unwrap_or_default();
        assert_eq!(first("Headphones (WH-1000XM4 Stereo)"), "Sony WH-1000XM4");
        assert_eq!(first("Kulaklık (2- HyperX Cloud II)"), "HyperX Cloud II");
        assert!(first("Headset (AirPods Pro Hands-Free AG Audio)").starts_with("Apple AirPods Pro"));
        for d in [
            "Hoparlör (Realtek(R) Audio)",
            "Speakers (High Definition Audio Device)",
            "Kulaklık (USB Audio Device)",
            "default",
            "",
            "()",
        ] {
            assert!(guess(d).is_empty(), "{d}: {:?}", names(guess(d)));
        }
    }
}
