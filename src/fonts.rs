//! Rust, fonts.rs, sistem fontlarını egui'ye yedek olarak ekler — küçük temel yedek açılışta, büyük CJK fontları ihtiyaç olunca

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

/// Açılışta yüklenen küçük yedekler (Arapça, İbranice, Kiril uzantıları, semboller)
#[cfg(windows)]
const BASE: &[&str] = &["segoeui.ttf", "seguisym.ttf"];
#[cfg(not(windows))]
const BASE: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
];

/// Başlıklar için kalın yazı tipi
#[cfg(windows)]
const BOLD: &[&str] = &["segoeuib.ttf"];
#[cfg(not(windows))]
const BOLD: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
];

/// Çince/Japonca/Korece — 5–20 MB, sadece böyle bir başlık görülünce yüklenir
#[cfg(windows)]
const CJK: &[&str] = &["msyh.ttc", "malgun.ttf", "meiryo.ttc"];
#[cfg(not(windows))]
const CJK: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
];

fn resolve(name: &str) -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        std::path::PathBuf::from(windir).join("Fonts").join(name)
    }
    #[cfg(not(windows))]
    {
        std::path::PathBuf::from(name)
    }
}

pub fn needs_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32,
            0x1100..=0x11FF   // Hangul Jamo
            | 0x3040..=0x30FF // Hiragana, Katakana
            | 0x3100..=0x312F // Bopomofo
            | 0x3400..=0x4DBF // CJK Ext A
            | 0x4E00..=0x9FFF // CJK
            | 0xAC00..=0xD7AF // Hangul
            | 0xF900..=0xFAFF // CJK uyumluluk
            | 0xFF00..=0xFFEF // tam genişlik
        )
    })
}

/// Ayarlarda sunulan, çoğu bilgisayarda bulunan yazı tipleri (ad, dosya); yalnızca kurulu olanlar görünür
#[cfg(windows)]
const OFFERED: &[(&str, &str)] = &[
    ("Arial", "arial.ttf"),
    ("Bahnschrift", "bahnschrift.ttf"),
    ("Calibri", "calibri.ttf"),
    ("Comic Sans", "comic.ttf"),
    ("Consolas", "consola.ttf"),
    ("Georgia", "georgia.ttf"),
    ("Trebuchet", "trebuc.ttf"),
    ("Verdana", "verdana.ttf"),
];
#[cfg(not(windows))]
const OFFERED: &[(&str, &str)] = &[
    ("Ubuntu", "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf"),
    ("Noto Sans", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
    (
        "Noto Serif",
        "/usr/share/fonts/truetype/noto/NotoSerif-Regular.ttf",
    ),
    (
        "Liberation Sans",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ),
    (
        "Liberation Mono",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    ),
];

/// Kurulu yazı tipleri: (ad, dosyanın yolu)
pub fn offered() -> Vec<(&'static str, String)> {
    OFFERED
        .iter()
        .map(|(n, f)| (*n, resolve(f)))
        .filter(|(_, p)| p.exists())
        .map(|(n, p)| (n, p.to_string_lossy().into_owned()))
        .collect()
}

/// Kullanıcının seçtiği yazı tipi ve (varsa) kalını
struct Own {
    regular: Vec<u8>,
    bold: Option<Vec<u8>>,
}

/// Kalın kardeşi olabilecek dosya adları: "arial" → "arialbd", "Inter-Regular" → "Inter-Bold"
fn bold_names(stem: &str) -> Vec<String> {
    let mut v = vec![format!("{stem}bd"), format!("{stem}b"), format!("{stem}-Bold")];
    for (a, b) in [("Regular", "Bold"), ("regular", "bold"), ("-R", "-B")] {
        if let Some(s) = stem.strip_suffix(a) {
            v.insert(0, format!("{s}{b}"));
        }
    }
    v
}

/// egui açamadığı yazı tipinde çöker: önce kenarda dene
fn usable(bytes: &[u8]) -> bool {
    let mut d = FontDefinitions::empty();
    d.font_data
        .insert("x".into(), FontData::from_owned(bytes.to_vec()));
    for f in [FontFamily::Proportional, FontFamily::Monospace] {
        d.families.insert(f, vec!["x".into()]);
    }
    std::panic::catch_unwind(|| {
        let f = egui::epaint::text::Fonts::new(1.0, 1024, d);
        f.has_glyph(&egui::FontId::proportional(14.0), 'a')
    })
    .unwrap_or(false)
}

impl Own {
    fn read(path: &str) -> Option<Self> {
        let path = std::path::Path::new(path);
        let good = |p: &std::path::Path| std::fs::read(p).ok().filter(|b| usable(b));
        let regular = good(path)?;
        let stem = path.file_stem()?.to_string_lossy().into_owned();
        let ext = path.extension()?.to_string_lossy().into_owned();
        let bold = bold_names(&stem)
            .iter()
            .find_map(|n| good(&path.with_file_name(format!("{n}.{ext}"))));
        Some(Self { regular, bold })
    }
}

pub struct Fonts {
    cjk_loaded: bool,
    cjk_missing: bool,
    own: Option<Own>,
}

impl Fonts {
    /// `own`: kullanıcının seçtiği dosya, boşsa sistemin yazı tipi
    pub fn install(ctx: &egui::Context, own: &str) -> Self {
        let own = Own::read(own);
        ctx.set_fonts(build(false, own.as_ref()));
        Self {
            cjk_loaded: false,
            cjk_missing: false,
            own,
        }
    }

    /// Yazı tipini değiştir; dosya açılamıyorsa eskisi kalır ve false döner
    pub fn change(&mut self, ctx: &egui::Context, path: &str) -> bool {
        let own = Own::read(path);
        if own.is_none() && !path.is_empty() {
            return false;
        }
        self.own = own;
        ctx.set_fonts(build(self.cjk_loaded, self.own.as_ref()));
        true
    }

    /// Verilen metinlerde CJK varsa CJK fontlarını bir kez yükler.
    pub fn check<'a>(&mut self, ctx: &egui::Context, mut texts: impl Iterator<Item = &'a str>) {
        if self.cjk_loaded || self.cjk_missing {
            return;
        }
        if texts.any(needs_cjk) {
            let defs = build(true, self.own.as_ref());
            if defs.font_data.keys().any(|k| k.starts_with("cjk-")) {
                ctx.set_fonts(defs);
                self.cjk_loaded = true;
            } else {
                self.cjk_missing = true; // sistemde yok; her seferinde diski tarama
            }
        }
    }
}

fn build(with_cjk: bool, own: Option<&Own>) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let mut add = |prefix: &str, list: &[&str], first_only: bool| {
        for name in list {
            if let Ok(bytes) = std::fs::read(resolve(name)) {
                let key = format!("{prefix}{name}");
                defs.font_data.insert(key.clone(), FontData::from_owned(bytes));
                for family in [FontFamily::Proportional, FontFamily::Monospace] {
                    defs.families.entry(family).or_default().push(key.clone());
                }
                if first_only {
                    break;
                }
            }
        }
    };
    // Linux'ta aynı fontun farklı dağıtım yolları var: ilk bulunan yeter
    add("base-", BASE, cfg!(not(windows)));
    if with_cjk {
        add("cjk-", CJK, cfg!(not(windows)));
    }
    // Windows'ta Segoe UI ana yazı tipi olsun (yerli görünüm)
    #[cfg(windows)]
    if let Some(list) = defs.families.get_mut(&FontFamily::Proportional) {
        if let Some(pos) = list.iter().position(|k| k == "base-segoeui.ttf") {
            let k = list.remove(pos);
            list.insert(0, k);
        }
    }
    // seçilen yazı tipi en öne; onda olmayan harfler sisteminkinden gelir
    if let Some(o) = own {
        defs.font_data
            .insert("own".into(), FontData::from_owned(o.regular.clone()));
        if let Some(list) = defs.families.get_mut(&FontFamily::Proportional) {
            list.insert(0, "own".into());
        }
    }
    // kalın aile: kalın font + normal ailenin geri kalanı (yedekler için)
    let system = || BOLD.iter().find_map(|n| std::fs::read(resolve(n)).ok());
    let bold = match own {
        Some(o) => Some(o.bold.clone().unwrap_or_else(|| o.regular.clone())),
        None => system(),
    };
    let has_bold = bold.is_some();
    if let Some(bytes) = bold {
        defs.font_data.insert("bold".into(), FontData::from_owned(bytes));
        let mut fam = vec!["bold".to_owned()];
        let rest = defs.families.get(&FontFamily::Proportional);
        fam.extend(rest.cloned().unwrap_or_default());
        defs.families.insert(FontFamily::Name("bold".into()), fam);
    }
    crate::theme::set_has_bold(has_bold);
    defs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_font_is_refused() {
        assert!(!usable(b"not a font at all"));
        assert!(!usable(&[]));
        assert!(Own::read("").is_none() && Own::read("/yok/boyle.ttf").is_none());
    }

    #[test]
    fn bold_sibling_names() {
        assert!(bold_names("arial").contains(&"arialbd".to_owned()));
        assert_eq!(bold_names("Inter-Regular")[0], "Inter-Bold");
        assert_eq!(bold_names("Ubuntu-R")[0], "Ubuntu-B");
    }
}
