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

pub struct Fonts {
    cjk_loaded: bool,
    cjk_missing: bool,
}

impl Fonts {
    pub fn install(ctx: &egui::Context) -> Self {
        ctx.set_fonts(build(false));
        Self {
            cjk_loaded: false,
            cjk_missing: false,
        }
    }

    /// Verilen metinlerde CJK varsa CJK fontlarını bir kez yükler.
    pub fn check<'a>(&mut self, ctx: &egui::Context, mut texts: impl Iterator<Item = &'a str>) {
        if self.cjk_loaded || self.cjk_missing {
            return;
        }
        if texts.any(needs_cjk) {
            let defs = build(true);
            if defs.font_data.keys().any(|k| k.starts_with("cjk-")) {
                ctx.set_fonts(defs);
                self.cjk_loaded = true;
            } else {
                self.cjk_missing = true; // sistemde yok; her seferinde diski tarama
            }
        }
    }
}

fn build(with_cjk: bool) -> FontDefinitions {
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
    // kalın aile: kalın font + normal ailenin geri kalanı (yedekler için)
    let mut has_bold = false;
    for name in BOLD {
        if let Ok(bytes) = std::fs::read(resolve(name)) {
            defs.font_data.insert("bold".into(), FontData::from_owned(bytes));
            let mut fam = vec!["bold".to_owned()];
            fam.extend(
                defs.families
                    .get(&FontFamily::Proportional)
                    .cloned()
                    .unwrap_or_default(),
            );
            defs.families.insert(FontFamily::Name("bold".into()), fam);
            has_bold = true;
            break;
        }
    }
    crate::theme::set_has_bold(has_bold);
    defs
}
