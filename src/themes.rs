//! Rust, themes.rs, tema renkleri — her temanın elle seçilmiş koyu ve açık hali, kullanıcının kendi temaları ve
//! paylaşım kodu. Renklerin ekranda nasıl kullanıldığı theme.rs'te.

use crate::theme::{contrast, from_u32, mix, rgb_u32};
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};

/// [sayfa, çubuklar, kart, düğme, menü, yazı, ikincil yazı, soluk, vurgu, ışık 1, ışık 2, ışık 3]
/// Işıklar sayfanın köşelerinden yayılan yumuşak renklerdir.
pub type Tones = [u32; 12];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group {
    /// RustCloud'un kendi temaları
    Own,
    /// kod editörlerinden tanınan açık lisanslı paletler
    Famous,
}

pub struct Theme {
    /// ayar dosyasındaki adı
    pub id: &'static str,
    tr: &'static str,
    en: &'static str,
    pub group: Group,
    pub dark: Tones,
    pub light: Tones,
}

impl Theme {
    pub fn name(&self) -> &'static str {
        if crate::i18n::en() {
            self.en
        } else {
            self.tr
        }
    }
}

const fn own(id: &'static str, tr: &'static str, en: &'static str, dark: Tones, light: Tones) -> Theme {
    Theme {
        id,
        tr,
        en,
        group: Group::Own,
        dark,
        light,
    }
}

const fn famous(id: &'static str, name: &'static str, dark: Tones, light: Tones) -> Theme {
    Theme {
        id,
        tr: name,
        en: name,
        group: Group::Famous,
        dark,
        light,
    }
}

/// Eski, düz SoundCloud görünümü; renkleri theme.rs'te
pub const CLASSIC: &str = "classic";
pub const DEFAULT: &str = "cloud";

#[rustfmt::skip]
pub static THEMES: [Theme; 32] = [
    own("cloud", "Bulut", "Cloud",
        [0x131317, 0x0d0d10, 0x1d1d23, 0x2c2c35, 0x222229, 0xf6f6f8, 0xadadb8, 0x72727f, 0xff5500, 0xff5500, 0x8a3ffc, 0x2a6bff],
        [0xf6f6f8, 0xffffff, 0xffffff, 0xe9e9ee, 0xffffff, 0x1a1a1f, 0x5f5f6a, 0x9d9da8, 0xf25100, 0xffb08a, 0xd9c2ff, 0xb5ccff]),
    own("snow", "Kar", "Snow",
        [0x0d1728, 0x080f1c, 0x17243b, 0x263857, 0x1c2b46, 0xf0f6ff, 0xaabedb, 0x6b80a3, 0x8fcfff, 0x4a86e0, 0x7fb4ff, 0x5b63d8],
        [0xeff5fc, 0xffffff, 0xffffff, 0xdce8f6, 0xffffff, 0x14263d, 0x4d6480, 0x92a7c0, 0x1f6fc4, 0xc3dcfa, 0xdde6ff, 0xb9e2f7]),
    own("rain", "Yağmur", "Rain",
        [0x10171f, 0x0a0f15, 0x1a2430, 0x2a3747, 0x202c3a, 0xeaf1f8, 0xa8b7c7, 0x6a7b8d, 0xffb35c, 0x2f6394, 0x3d4f9c, 0x9a6a3c],
        [0xeef2f6, 0xffffff, 0xffffff, 0xdde5ee, 0xffffff, 0x1a2632, 0x51627a, 0x94a4b5, 0xb8620c, 0xc2d5e8, 0xd3d9f2, 0xf5e0c4]),
    own("aurora", "Kutup ışığı", "Aurora",
        [0x07131a, 0x040c11, 0x0f222b, 0x193742, 0x132a35, 0xe8fbff, 0x98c1c9, 0x5c828b, 0x34e0c0, 0x19e3a7, 0x2b7cff, 0x9c4dff],
        [0xf0fafa, 0xffffff, 0xffffff, 0xd8f1ef, 0xffffff, 0x0e2a2f, 0x4a6b70, 0x92b0b4, 0x0c9c86, 0xa9f0da, 0xb5d2ff, 0xdcc6ff]),
    own("sakura", "Sakura", "Sakura",
        [0x1c1319, 0x140c11, 0x2c1f27, 0x44303c, 0x352630, 0xfff1f6, 0xd8b3c2, 0x957482, 0xff92b8, 0xff7aa8, 0xffb27a, 0xa98bff],
        [0xfff5f8, 0xffffff, 0xffffff, 0xffe3ec, 0xffffff, 0x3c1f2b, 0x8b6072, 0xc9a4b3, 0xe8487f, 0xffbdd2, 0xffe0b8, 0xd5c6ff]),
    own("space", "Uzay", "Space",
        [0x0c0a1c, 0x070612, 0x17142e, 0x2a2550, 0x1e1a3c, 0xf3f0ff, 0xb0a8d8, 0x716a9c, 0xa58bff, 0x4a2fb8, 0x1f3f9e, 0x7a2a78],
        [0xf5f2fd, 0xffffff, 0xffffff, 0xe7e0fa, 0xffffff, 0x231b45, 0x5f5688, 0xa29aca, 0x6a45d8, 0xd6c8ff, 0xc6d4ff, 0xf6cfe8]),
    own("sea", "Deniz altı", "Under the sea",
        [0x041a24, 0x02111a, 0x0a2b38, 0x134454, 0x0e3644, 0xe6faff, 0x93c6d2, 0x568391, 0x3fe0d0, 0x0a7fb0, 0x0aa08c, 0x1f4fae],
        [0xe9f8fb, 0xffffff, 0xffffff, 0xcfeef4, 0xffffff, 0x0a2c36, 0x42697a, 0x88aeba, 0x067f86, 0x9fe0ee, 0xa8efdc, 0xb4d0ff]),
    own("fireflies", "Ateş böcekleri", "Fireflies",
        [0x0a1614, 0x060e0d, 0x122420, 0x1f3a34, 0x172e29, 0xf1f8ec, 0xa6bfae, 0x66806f, 0xffd24a, 0x1c5a4a, 0x24507a, 0x6a7a24],
        [0xf5f9ec, 0xffffff, 0xffffff, 0xe3efd0, 0xffffff, 0x1d2c18, 0x536648, 0x9aac8c, 0x8a6a00, 0xfbe9a8, 0xcdeab8, 0xbfe6dc]),
    own("autumn", "Sonbahar", "Autumn",
        [0x1c110d, 0x130b08, 0x2b1b15, 0x442c22, 0x35221b, 0xfff3e8, 0xdbb69f, 0x967561, 0xff8f3c, 0xc2481e, 0x8a2f2a, 0xd69a2c],
        [0xfdf5ea, 0xffffff, 0xffffff, 0xf8e4cc, 0xffffff, 0x3a2116, 0x80604e, 0xbfa08c, 0xb8500e, 0xffd3a0, 0xffc2a6, 0xfbe6a4]),
    own(CLASSIC, "Klasik SoundCloud", "Classic SoundCloud",
        [0x121212, 0x121212, 0x1a1a1a, 0x262626, 0x202020, 0xffffff, 0x999999, 0x606060, 0xff5500, 0x121212, 0x121212, 0x121212],
        [0xffffff, 0x333333, 0xf8f8f8, 0xf2f2f2, 0xffffff, 0x222222, 0x707070, 0xbebebe, 0xff5500, 0xffffff, 0xffffff, 0xffffff]),
    own("amoled", "Zifiri", "AMOLED black",
        [0x000000, 0x000000, 0x111113, 0x222226, 0x161619, 0xffffff, 0xa9a9b3, 0x6b6b75, 0xff5500, 0x000000, 0x000000, 0x000000],
        [0xffffff, 0xffffff, 0xf5f5f7, 0xebebef, 0xffffff, 0x0b0b0d, 0x5b5b63, 0x9a9aa3, 0xff5500, 0xffffff, 0xffffff, 0xffffff]),
    own("sunset", "Gün batımı", "Sunset",
        [0x1b0f18, 0x130a11, 0x2b1924, 0x432835, 0x342130, 0xfff2ec, 0xdcb0a8, 0x97736f, 0xff7d4d, 0xff6a3d, 0xff3d81, 0x7b3dff],
        [0xfff6f0, 0xffffff, 0xffffff, 0xffe5d8, 0xffffff, 0x3b1c14, 0x8a5c4e, 0xc7a294, 0xe8541d, 0xffc3a3, 0xffb7cf, 0xd8c2ff]),
    own("neon", "Neon şehir", "Neon city",
        [0x0f0a20, 0x090517, 0x1b1336, 0x2c2054, 0x221843, 0xf6f0ff, 0xb9a9e3, 0x7869a4, 0xff4fb4, 0xff2fa0, 0x6a3cff, 0x00d5ff],
        [0xfaf5ff, 0xffffff, 0xffffff, 0xeee0ff, 0xffffff, 0x26134a, 0x6d5a94, 0xae9fcd, 0xd6249f, 0xffb8e0, 0xcfbcff, 0xb0ecff]),
    own("ocean", "Okyanus", "Ocean",
        [0x06171f, 0x030f15, 0x0d2733, 0x173c4c, 0x113140, 0xe9f8ff, 0x99c1d3, 0x5c8396, 0x35bdf2, 0x0094d8, 0x00bfa5, 0x2747ff],
        [0xf0f8fc, 0xffffff, 0xffffff, 0xd8edf8, 0xffffff, 0x0c2836, 0x48697a, 0x90adbb, 0x0a86c4, 0xa8dcf7, 0xaeeee2, 0xb9c6ff]),
    own("midnight", "Gece mavisi", "Midnight",
        [0x0b1022, 0x070b19, 0x141c36, 0x212c50, 0x18213f, 0xeaf0ff, 0x9fadd6, 0x65729c, 0x6b9bff, 0x2f5bff, 0x7a4dff, 0x00a9ff],
        [0xf2f5ff, 0xffffff, 0xffffff, 0xe0e8ff, 0xffffff, 0x141d3b, 0x53608a, 0x97a2c8, 0x3a68f5, 0xb4c8ff, 0xd5c4ff, 0xb0e4ff]),
    own("lavender", "Lavanta", "Lavender",
        [0x15121f, 0x0e0c16, 0x211c31, 0x342c4d, 0x2a233d, 0xf5f1ff, 0xbbb0da, 0x7f749f, 0xb897ff, 0x9b6bff, 0xff7fcf, 0x5e7bff],
        [0xf8f5ff, 0xffffff, 0xffffff, 0xebe2ff, 0xffffff, 0x2a1f47, 0x6a5e8c, 0xaba0c8, 0x7b4fe0, 0xd7c4ff, 0xffc8e8, 0xc3ceff]),
    own("wine", "Vişne", "Cherry",
        [0x1a0a12, 0x12060c, 0x2a131e, 0x41202f, 0x321826, 0xffeff5, 0xd3a5b8, 0x8f6577, 0xff5c8a, 0xff2d6b, 0x8f1f6b, 0xff7a3d],
        [0xfff4f7, 0xffffff, 0xffffff, 0xffe0e9, 0xffffff, 0x3a1020, 0x85536a, 0xc499aa, 0xd81f5f, 0xffb3cb, 0xf0b8e6, 0xffcfae]),
    own("forest", "Orman", "Forest",
        [0x0b1611, 0x07100c, 0x13241b, 0x20382b, 0x182b21, 0xeaf6ef, 0xa0bfae, 0x64816f, 0x40d98a, 0x1fae66, 0x0f8f7d, 0x93b83a],
        [0xf1f7f3, 0xffffff, 0xffffff, 0xdcefe4, 0xffffff, 0x12261b, 0x4b6757, 0x91ab9b, 0x12935a, 0xb5e8cb, 0xb5e6e0, 0xe0ebae]),
    own("citrus", "Limon", "Citrus",
        [0x15160b, 0x0e0f06, 0x232512, 0x383b1e, 0x2b2d17, 0xfbfbe9, 0xc4c69c, 0x84865f, 0xd7e34a, 0xc3d82c, 0x4fbf5a, 0xffb52e],
        [0xfafbee, 0xffffff, 0xffffff, 0xecefcb, 0xffffff, 0x292b10, 0x626540, 0xa8ab84, 0x71800a, 0xe4eca0, 0xc3ebc0, 0xffe5ae]),
    own("coffee", "Kahve", "Coffee",
        [0x17110d, 0x0f0a07, 0x251b14, 0x3a2b21, 0x2d221a, 0xf9f0e8, 0xcbb29f, 0x8a7564, 0xe3a85c, 0xb5651d, 0x7a3b1e, 0xd99a3f],
        [0xfaf5ef, 0xfffdfa, 0xfffdfa, 0xf0e3d4, 0xfffdfa, 0x33231a, 0x765e4c, 0xb39d8b, 0xa9651f, 0xf1d2ac, 0xe9c0a6, 0xf6e2b5]),
    own("mono", "Tek renk", "Mono",
        [0x121212, 0x0c0c0c, 0x1d1d1d, 0x2e2e2e, 0x232323, 0xf4f4f4, 0xababab, 0x707070, 0xf0f0f0, 0x4a4a4a, 0x303030, 0x3c3c3c],
        [0xf6f6f6, 0xffffff, 0xffffff, 0xe8e8e8, 0xffffff, 0x161616, 0x5e5e5e, 0x9c9c9c, 0x1c1c1c, 0xdadada, 0xe6e6e6, 0xcfcfcf]),
    famous("catppuccin", "Catppuccin",
        [0x1e1e2e, 0x181825, 0x28293c, 0x3b3c51, 0x2a2b3d, 0xcdd6f4, 0xa6adc8, 0x6c7086, 0xcba6f7, 0xcba6f7, 0x89b4fa, 0xf5c2e7],
        [0xeff1f5, 0xe6e9ef, 0xf9fafc, 0xdce0e8, 0xf9fafc, 0x4c4f69, 0x64677d, 0x9ca0b0, 0x8839ef, 0xd8c2ff, 0xbcd2ff, 0xf7c8ea]),
    famous("tokyonight", "Tokyo Night",
        [0x1a1b26, 0x16161e, 0x242638, 0x333850, 0x24283b, 0xc0caf5, 0x9aa5ce, 0x626a94, 0x7aa2f7, 0x7aa2f7, 0xbb9af7, 0x7dcfff],
        [0xe1e2e7, 0xd4d6e0, 0xf0f1f5, 0xcdd1df, 0xf0f1f5, 0x343b58, 0x565f89, 0x8c93b3, 0x2e6fd9, 0xbcd3fb, 0xdcc9fa, 0xb8e3f2]),
    famous("dracula", "Dracula",
        [0x282a36, 0x21222c, 0x333544, 0x484b60, 0x343746, 0xf8f8f2, 0xb9bdd6, 0x7783b5, 0xbd93f9, 0xbd93f9, 0xff79c6, 0x8be9fd],
        [0xfffbeb, 0xf5f0dc, 0xfffef8, 0xeae5d2, 0xfffef8, 0x1f1f1f, 0x6c664b, 0xa9a48c, 0x644ac9, 0xd9ccff, 0xffc7de, 0xbfe9f7]),
    famous("nord", "Nord",
        [0x2e3440, 0x272c36, 0x39404e, 0x4a5366, 0x3b4252, 0xeceff4, 0xc0c8d6, 0x8590a8, 0x88c0d0, 0x88c0d0, 0x5e81ac, 0xb48ead],
        [0xeceff4, 0xe5e9f0, 0xf9fafb, 0xd8dee9, 0xf9fafb, 0x2e3440, 0x4c566a, 0x94a0b4, 0x4a709f, 0xc5e0e8, 0xc6d4e8, 0xe4d3e1]),
    famous("rosepine", "Rosé Pine",
        [0x191724, 0x13111c, 0x232136, 0x363249, 0x26233a, 0xe0def4, 0x9c98b8, 0x6e6a86, 0xebbcba, 0xeb6f92, 0xc4a7e7, 0x31748f],
        [0xfaf4ed, 0xfffaf3, 0xfffaf3, 0xf2e6dc, 0xfffaf3, 0x524d74, 0x6d6889, 0xa8a3b3, 0xb4637a, 0xf3cfd3, 0xe2d5ea, 0xc3dde1]),
    famous("gruvbox", "Gruvbox",
        [0x282828, 0x1d2021, 0x343231, 0x504945, 0x3c3836, 0xfbf1c7, 0xc9b99a, 0x8b7d6f, 0xfe8019, 0xfe8019, 0xfb4934, 0xb8bb26],
        [0xfbf1c7, 0xf2e5bc, 0xfdf8dd, 0xebdbb2, 0xfdf8dd, 0x3c3836, 0x665c54, 0xa89984, 0xaf3a03, 0xf6c48b, 0xf3b0a0, 0xdedc9a]),
    famous("everforest", "Everforest",
        [0x2d353b, 0x232a2e, 0x364147, 0x465258, 0x38434a, 0xe9e0ca, 0xb0bbae, 0x7a8478, 0xa7c080, 0xa7c080, 0x7fbbb3, 0xdbbc7f],
        [0xfdf6e3, 0xf4f0d9, 0xfffcf2, 0xe9e5cf, 0xfffcf2, 0x47555c, 0x606c65, 0xa6b0a0, 0x6f8200, 0xdfe6ae, 0xbfe3da, 0xf6e1a6]),
    famous("kanagawa", "Kanagawa",
        [0x1f1f28, 0x16161d, 0x2a2a37, 0x3a3a4b, 0x2a2a37, 0xdcd7ba, 0xb0ab91, 0x727169, 0x7e9cd8, 0x7e9cd8, 0x957fb8, 0xe6c384],
        [0xf2ecbc, 0xe9e1ab, 0xf9f5d6, 0xe4dba4, 0xf9f5d6, 0x43436c, 0x66635a, 0xa09a7c, 0x4d699b, 0xc3d0ea, 0xd9c9ea, 0xf0dc90]),
    famous("onedark", "One Dark",
        [0x282c34, 0x21252b, 0x323741, 0x434a57, 0x323842, 0xe2e5eb, 0xabb2bf, 0x717988, 0x61afef, 0x61afef, 0xc678dd, 0x98c379],
        [0xfafafa, 0xf0f0f1, 0xffffff, 0xe5e5e6, 0xffffff, 0x383a42, 0x696c77, 0xa0a1a7, 0x4078f2, 0xc4d6ff, 0xe6c6ee, 0xcfe6c8]),
    famous("solarized", "Solarized",
        [0x002b36, 0x00212b, 0x073642, 0x124a58, 0x0a3c49, 0xeee8d5, 0x98a8a8, 0x5f777e, 0x2aa198, 0x268bd2, 0x2aa198, 0x6c71c4],
        [0xfdf6e3, 0xf4edd9, 0xfffbf0, 0xeee8d5, 0xfffbf0, 0x073642, 0x586e75, 0x93a1a1, 0x1f7db8, 0xc6dff2, 0xbfe5df, 0xd8d8f3]),
    famous("ayu", "Ayu",
        [0x0d1017, 0x080a0f, 0x171b24, 0x262c38, 0x1b202a, 0xe2dfd6, 0x9ba2aa, 0x626a76, 0xe6b450, 0xe6b450, 0xff8f40, 0x39bae6],
        [0xf8f9fa, 0xffffff, 0xffffff, 0xe9ebee, 0xffffff, 0x3d424d, 0x666c75, 0xa3a9b0, 0xd9660a, 0xffe0b0, 0xffd0ad, 0xbfe6f7]),
];

pub fn find(id: &str) -> Option<&'static Theme> {
    THEMES.iter().find(|t| t.id == id)
}

/// Kullanıcının kendi teması: altı renk seçilir, gerisi onlardan türetilir
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MyTheme {
    pub id: u64,
    pub name: String,
    /// sayfa, düğme/kart, yazı, vurgu, ışık 1, ışık 2
    pub colors: [u32; 6],
}

/// Ayarda "my:12" diye saklanır
const MINE: &str = "my:";
const CODE: &str = "rustcloud-tema:";
pub const NAME_MAX: usize = 24;

impl MyTheme {
    /// Renk alanlarının adları (düzenleyicide)
    pub fn fields() -> [&'static str; 6] {
        [
            t!("Sayfa", "Page"),
            t!("Kart ve düğme", "Cards & buttons"),
            t!("Yazı", "Text"),
            t!("Vurgu", "Accent"),
            t!("Işık 1", "Glow 1"),
            t!("Işık 2", "Glow 2"),
        ]
    }

    pub fn key(&self) -> String {
        format!("{MINE}{}", self.id)
    }

    pub fn is_dark(&self) -> bool {
        crate::theme::luma(from_u32(self.colors[0])) < 128.0
    }

    pub fn tones(&self) -> Tones {
        let [bg, raised, text, accent, g1, g2] = self.colors.map(from_u32);
        let dark = self.is_dark();
        // zeminle karışan bir yazı rengi seçilse de okunur kalsın
        let text = readable(text, bg, 7.0);
        let end = if dark { Color32::BLACK } else { Color32::WHITE };
        let u = rgb_u32;
        [
            u(bg),
            u(mix(bg, end, if dark { 0.32 } else { 0.7 })),
            u(mix(bg, raised, 0.45)),
            u(raised),
            u(mix(mix(bg, raised, 0.6), end, if dark { 0.0 } else { 0.4 })),
            u(text),
            u(readable(mix(text, bg, 0.34), bg, 4.5)),
            u(mix(text, bg, 0.58)),
            u(readable(accent, bg, 2.4)),
            u(g1),
            u(g2),
            u(mix(g1, g2, 0.5)),
        ]
    }

    /// Paylaşılabilir metin: ad ve altı renk
    pub fn code(&self) -> String {
        let hex: Vec<String> = self.colors.iter().map(|c| format!("{c:06x}")).collect();
        format!("{CODE}{}|{}", self.name.replace(['|', '\n'], " "), hex.join("-"))
    }

    /// Bir sohbetten kopyalanmış, etrafında başka yazı da olabilen kodu oku
    pub fn parse(text: &str) -> Option<MyTheme> {
        let body = &text[text.find(CODE)? + CODE.len()..];
        let (name, hex) = body.split_once('|')?;
        let mut colors = [0u32; 6];
        let mut parts = hex.split('-');
        for c in colors.iter_mut() {
            let digits: String = parts
                .next()?
                .chars()
                .take_while(char::is_ascii_hexdigit)
                .collect();
            if digits.len() != 6 {
                return None;
            }
            *c = u32::from_str_radix(&digits, 16).ok()?;
        }
        Some(MyTheme {
            id: 0,
            name: clean_name(name),
            colors,
        })
    }

    /// Bir renkten uyumlu tema üret. `spread`: ışıkların vurgudan ne kadar uzağa düşeceği (0..1 renk çemberi)
    pub fn from_hue(hue: f32, spread: f32, dark: bool) -> [u32; 6] {
        let c = |h: f32, s: f32, l: f32| rgb_u32(hsl(hue + h, s, l));
        if dark {
            [
                c(0.0, 0.34, 0.085),
                c(0.0, 0.28, 0.21),
                c(0.0, 0.55, 0.965),
                c(0.0, 0.92, 0.66),
                c(spread * 0.5, 0.85, 0.52),
                c(-spread, 0.8, 0.52),
            ]
        } else {
            [
                c(0.0, 0.5, 0.97),
                c(0.0, 0.55, 0.91),
                c(0.0, 0.45, 0.14),
                c(0.0, 0.8, 0.44),
                c(spread * 0.5, 0.9, 0.82),
                c(-spread, 0.85, 0.82),
            ]
        }
    }
}

pub fn clean_name(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// `c`yi `bg` üstünde en az `need` karşıtlığa ulaşana dek siyaha/beyaza yaklaştır
fn readable(c: Color32, bg: Color32, need: f32) -> Color32 {
    let end = if contrast(bg, Color32::WHITE) >= contrast(bg, Color32::BLACK) {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    (0..=20)
        .map(|k| mix(c, end, k as f32 / 20.0))
        .find(|c| contrast(*c, bg) >= need)
        .unwrap_or(end)
}

fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h.rem_euclid(1.0) * 12.0) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(f(0.0), f(8.0), f(4.0))
}

/// Bir rengin çember üstündeki yeri (0..1)
pub fn hue(c: Color32) -> f32 {
    crate::ambient::hsv(c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0).0
}

/// Seçili görünüm: hazır tema ya da kullanıcınınki. Bilinmeyen ad varsayılana düşer.
pub struct Chosen {
    pub classic: bool,
    pub dark: bool,
    pub tones: Tones,
}

pub fn choose(look: &str, mine: &[MyTheme], dark: bool) -> Chosen {
    let my = look
        .strip_prefix(MINE)
        .and_then(|id| mine.iter().find(|m| m.id.to_string() == id));
    if let Some(m) = my {
        return Chosen {
            classic: false,
            dark: m.is_dark(),
            tones: m.tones(),
        };
    }
    let t = find(look).unwrap_or(&THEMES[0]);
    Chosen {
        classic: t.id == CLASSIC,
        dark,
        tones: if dark { t.dark } else { t.light },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_is_readable() {
        let mut bad = Vec::new();
        for t in &THEMES {
            for (mode, tones) in [("koyu", t.dark), ("açık", t.light)] {
                let [bg, _, card, raised, popup, text, sub, _, accent, ..] = tones.map(from_u32);
                let mut need = |what: &str, c: Color32, on: Color32, min: f32| {
                    let got = contrast(c, on);
                    if got < min {
                        bad.push(format!("{} {mode} {what}: {got:.2} < {min}", t.id));
                    }
                };
                for (n, on) in [("sayfa", bg), ("kart", card), ("menü", popup)] {
                    need(&format!("yazı/{n}"), text, on, 7.0);
                    need(&format!("ikincil/{n}"), sub, on, 4.5);
                }
                need("yazı/düğme", text, raised, 6.0);
                need("vurgu/sayfa", accent, bg, 2.8);
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn ids_are_unique_and_old_names_still_work() {
        for (i, t) in THEMES.iter().enumerate() {
            assert!(THEMES[i + 1..].iter().all(|o| o.id != t.id), "{}", t.id);
        }
        // 0.9'daki adlar
        for old in ["cloud", "classic", "amoled", "midnight", "forest", "wine"] {
            assert!(find(old).is_some(), "{old}");
        }
        assert_eq!(choose("silinmiş", &[], true).tones, THEMES[0].dark);
        assert!(choose(CLASSIC, &[], false).classic);
    }

    #[test]
    fn own_theme_round_trips_through_its_code() {
        let m = MyTheme {
            id: 7,
            name: "Gece | sisi".into(),
            colors: [0x101020, 0x303050, 0xf0f0ff, 0xff66cc, 0x3366ff, 0x00ffaa],
        };
        let code = m.code();
        let back = MyTheme::parse(&format!("bak şuna: {code} güzel mi?")).unwrap();
        assert_eq!((back.name.as_str(), back.colors), ("Gece   sisi", m.colors));
        assert!(MyTheme::parse("rustcloud-tema:a|123456-12").is_none());
        assert!(MyTheme::parse("merhaba").is_none());
        assert_eq!(choose("my:7", &[m.clone()], false).tones, m.tones());
        assert!(choose("my:7", &[m], false).dark);
    }

    #[test]
    fn unreadable_picks_are_corrected() {
        let m = MyTheme {
            colors: [0x202020, 0x303030, 0x222222, 0x212121, 0, 0],
            ..Default::default()
        };
        let [bg, .., text, sub, _, accent, _, _, _] = m.tones().map(from_u32);
        assert!(contrast(text, bg) >= 7.0 && contrast(sub, bg) >= 4.5 && contrast(accent, bg) >= 2.4);
    }

    #[test]
    fn generated_themes_are_usable_all_around_the_wheel() {
        for k in 0..24 {
            for dark in [true, false] {
                let m = MyTheme {
                    colors: MyTheme::from_hue(k as f32 / 24.0, 0.18, dark),
                    ..Default::default()
                };
                assert_eq!(m.is_dark(), dark);
                let [bg, _, _, _, popup, text, ..] = m.tones().map(from_u32);
                assert!(
                    contrast(text, bg) >= 7.0 && contrast(text, popup) >= 7.0,
                    "{k} {dark}"
                );
            }
        }
        assert_eq!(hsl(0.0, 1.0, 0.5), Color32::from_rgb(255, 0, 0));
        assert_eq!(hsl(1.0 / 3.0, 1.0, 0.5), Color32::from_rgb(0, 255, 0));
    }
}
