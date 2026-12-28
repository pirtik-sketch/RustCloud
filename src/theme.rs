//! Rust, theme.rs, renk paleti (görünüm + koyu/açık + vurgu rengi), köşe yuvarlaklığı ve kalın yazı tipi

use eframe::egui::{self, Color32, FontFamily, FontId, Stroke};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

/// Hazır görünümler. `Classic` SoundCloud'un düz, köşeli hali; diğerleri aynı düzeni yumuşatır.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Cloud,
    Classic,
    Amoled,
    Midnight,
    Forest,
    Wine,
}

impl Look {
    pub const ALL: [Look; 6] = [
        Look::Cloud,
        Look::Classic,
        Look::Amoled,
        Look::Midnight,
        Look::Forest,
        Look::Wine,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Look::Cloud => t!("Bulut", "Cloud"),
            Look::Classic => t!("Klasik SoundCloud", "Classic SoundCloud"),
            Look::Amoled => t!("Zifiri", "AMOLED black"),
            Look::Midnight => t!("Gece mavisi", "Midnight"),
            Look::Forest => t!("Orman", "Forest"),
            Look::Wine => t!("Vişne", "Cherry"),
        }
    }

    /// Koyu zemin rengi
    pub fn base(self) -> Color32 {
        match self {
            Look::Cloud => Color32::from_rgb(17, 17, 20),
            Look::Classic => Color32::from_rgb(18, 18, 18),
            Look::Amoled => Color32::BLACK,
            Look::Midnight => Color32::from_rgb(12, 17, 32),
            Look::Forest => Color32::from_rgb(12, 23, 19),
            Look::Wine => Color32::from_rgb(28, 12, 20),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// düz çizgili, köşeli SoundCloud görünümü
    pub classic: bool,
    /// opak zemin rengi (dolu düğmelerin yazısı ve karışımlar için)
    pub bg: Color32,
    /// orta alanın dolgusu; arkada kapak rengi varken saydam
    pub page: Color32,
    /// üst çubuk (SoundCloud'da açık temada da koyu)
    pub header: Color32,
    pub header_text: Color32,
    pub header_sub: Color32,
    pub header_field: Color32,
    pub card: Color32,
    pub surface: Color32,
    pub surface_hi: Color32,
    /// içerik üstünde açılan menü ve pencereler (hep opak)
    pub popup: Color32,
    /// alt oynatıcı çubuğu
    pub bar: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub faint: Color32,
    pub outline: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
}

const fn classic_dark(accent: Color32) -> Palette {
    Palette {
        dark: true,
        classic: true,
        bg: Color32::from_rgb(18, 18, 18),
        page: Color32::from_rgb(18, 18, 18),
        header: Color32::from_rgb(18, 18, 18),
        header_text: Color32::from_rgb(255, 255, 255),
        header_sub: Color32::from_rgb(170, 170, 170),
        header_field: Color32::from_rgb(48, 48, 48),
        card: Color32::from_rgb(26, 26, 26),
        surface: Color32::from_rgb(38, 38, 38),
        surface_hi: Color32::from_rgb(52, 52, 52),
        popup: Color32::from_rgb(32, 32, 32),
        bar: Color32::from_rgb(28, 28, 28),
        text: Color32::from_rgb(255, 255, 255),
        secondary: Color32::from_rgb(153, 153, 153),
        faint: Color32::from_rgb(96, 96, 96),
        outline: Color32::from_rgb(48, 48, 48),
        accent,
        on_accent: Color32::from_rgb(255, 255, 255),
    }
}

const fn classic_light(accent: Color32) -> Palette {
    Palette {
        dark: false,
        classic: true,
        bg: Color32::from_rgb(255, 255, 255),
        page: Color32::from_rgb(255, 255, 255),
        header: Color32::from_rgb(51, 51, 51),
        header_text: Color32::from_rgb(255, 255, 255),
        header_sub: Color32::from_rgb(204, 204, 204),
        header_field: Color32::from_rgb(229, 229, 229),
        card: Color32::from_rgb(248, 248, 248),
        surface: Color32::from_rgb(242, 242, 242),
        surface_hi: Color32::from_rgb(229, 229, 229),
        popup: Color32::from_rgb(255, 255, 255),
        bar: Color32::from_rgb(242, 242, 242),
        text: Color32::from_rgb(34, 34, 34),
        secondary: Color32::from_rgb(118, 118, 118),
        faint: Color32::from_rgb(190, 190, 190),
        outline: Color32::from_rgb(229, 229, 229),
        accent,
        on_accent: Color32::from_rgb(255, 255, 255),
    }
}

/// Yumuşak görünümler: yüzeyler zeminin üstünde ince saydam katmanlardır, böylece arkadaki kapak rengi süzülür
fn soft(look: Look, dark: bool, accent: Color32, ambient: bool) -> Palette {
    let on_accent = if luma(accent) > 170.0 {
        Color32::from_rgb(20, 20, 20)
    } else {
        Color32::WHITE
    };
    if !dark {
        let ink = |a: u8| Color32::from_black_alpha(a);
        return Palette {
            classic: false,
            page: if ambient {
                Color32::TRANSPARENT
            } else {
                Color32::from_rgb(250, 250, 251)
            },
            header: Color32::from_rgba_unmultiplied(38, 38, 42, if ambient { 232 } else { 255 }),
            card: ink(9),
            surface: ink(16),
            surface_hi: ink(28),
            outline: ink(24),
            bar: if ambient {
                Color32::from_rgba_unmultiplied(255, 255, 255, 205)
            } else {
                Color32::WHITE
            },
            header_field: Color32::from_rgb(236, 236, 238),
            secondary: Color32::from_rgb(98, 98, 104),
            faint: Color32::from_rgb(165, 165, 172),
            on_accent,
            ..classic_light(accent)
        };
    }
    let base = look.base();
    let glow = |a: u8| Color32::from_white_alpha(a);
    // zifiri siyahta katmanlar biraz daha belirgin olmalı
    let k = if look == Look::Amoled { 4 } else { 0 };
    Palette {
        classic: false,
        bg: base,
        page: if ambient { Color32::TRANSPARENT } else { base },
        header: if ambient {
            Color32::from_black_alpha(86)
        } else {
            mix(base, Color32::BLACK, 0.35)
        },
        header_sub: Color32::from_rgb(178, 178, 184),
        header_field: glow(24 + k),
        card: glow(11 + k),
        surface: glow(19 + k),
        surface_hi: glow(34 + k),
        popup: mix(base, Color32::from_rgb(120, 120, 134), 0.16),
        bar: if ambient {
            Color32::from_black_alpha(128)
        } else {
            mix(base, Color32::WHITE, 0.045)
        },
        secondary: Color32::from_rgb(172, 172, 180),
        faint: Color32::from_rgb(108, 108, 118),
        outline: glow(24 + k),
        on_accent,
        ..classic_dark(accent)
    }
}

/// Algılanan parlaklık, 0..255
pub fn luma(c: Color32) -> f32 {
    c.r() as f32 * 0.3 + c.g() as f32 * 0.59 + c.b() as f32 * 0.11
}

pub const ORANGE: Color32 = Color32::from_rgb(255, 85, 0);

/// (Türkçe ad, İngilizce ad, renk)
pub const ACCENTS: [(&str, &str, Color32); 6] = [
    ("Turuncu", "Orange", ORANGE),
    ("Pembe", "Pink", Color32::from_rgb(255, 64, 129)),
    ("Mor", "Purple", Color32::from_rgb(170, 110, 255)),
    ("Mavi", "Blue", Color32::from_rgb(64, 156, 255)),
    ("Yeşil", "Green", Color32::from_rgb(30, 215, 96)),
    ("Sarı", "Yellow", Color32::from_rgb(255, 200, 40)),
];

/// Kaydırma çubuğuna ayrılan genişlik
pub const SCROLL_GUTTER: f32 = 10.0;

static PALETTE: RwLock<Palette> = RwLock::new(classic_dark(ORANGE));
static HAS_BOLD: AtomicBool = AtomicBool::new(false);

pub fn p() -> Palette {
    *PALETTE.read().unwrap()
}

/// `ambient`: sayfanın arkasında bulanık kapak çizilecek (klasik görünümde yok sayılır)
pub fn set(ctx: &egui::Context, look: Look, is_dark: bool, accent: Color32, ambient: bool) {
    let pal = match (look, is_dark) {
        (Look::Classic, true) => classic_dark(accent),
        (Look::Classic, false) => classic_light(accent),
        _ => soft(look, is_dark, accent, ambient),
    };
    *PALETTE.write().unwrap() = pal;
    // egui 0.29 sistem temasını kendisi izleyip stili değiştirebilir; bizim paletimiz geçerli olsun
    ctx.set_theme(if is_dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    apply_visuals(ctx, &pal);
}

/// Köşe yuvarlaklığı: klasik görünümde `flat`, diğerlerinde `soft`
pub fn r(flat: f32, soft: f32) -> f32 {
    if p().classic {
        flat
    } else {
        soft
    }
}

pub fn set_has_bold(v: bool) {
    HAS_BOLD.store(v, Ordering::Relaxed);
}

/// Kalın yazı (sistemde kalın font yoksa normal)
pub fn bold(size: f32) -> FontId {
    if HAS_BOLD.load(Ordering::Relaxed) {
        FontId::new(size, FontFamily::Name("bold".into()))
    } else {
        FontId::proportional(size)
    }
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    let mut style = (*ctx.style()).clone();
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.popup;
    v.window_stroke = Stroke::new(1.0_f32, p.outline);
    v.extreme_bg_color = mix(
        p.popup,
        if p.dark { Color32::WHITE } else { Color32::BLACK },
        0.06,
    );
    v.faint_bg_color = p.card;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0_f32, p.on_accent);
    v.hyperlink_color = p.accent;
    v.override_text_color = None;
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.fg_stroke.color = p.text;
    }
    v.widgets.noninteractive.fg_stroke.color = p.secondary;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.outline);
    v.widgets.inactive.weak_bg_fill = p.surface;
    v.widgets.inactive.bg_fill = p.surface_hi;
    v.widgets.hovered.weak_bg_fill = p.surface_hi;
    v.widgets.hovered.bg_fill = p.surface_hi;
    v.widgets.active.weak_bg_fill = p.surface_hi;
    v.widgets.inactive.rounding = egui::Rounding::same(6.0);
    v.widgets.hovered.rounding = egui::Rounding::same(6.0);
    v.widgets.active.rounding = egui::Rounding::same(6.0);
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    // pencere başlığı ayrı bir şerit gibi durmasın
    v.widgets.open.weak_bg_fill = p.popup;
    v.widgets.open.bg_fill = p.surface_hi;
    let soft = !p.classic;
    v.window_rounding = egui::Rounding::same(if soft { 14.0 } else { 10.0 });
    v.menu_rounding = egui::Rounding::same(if soft { 10.0 } else { 6.0 });
    if soft {
        let shadow = egui::epaint::Shadow {
            offset: egui::vec2(0.0, 8.0),
            blur: 28.0,
            spread: 0.0,
            color: Color32::from_black_alpha(if p.dark { 130 } else { 60 }),
        };
        v.window_shadow = shadow;
        v.popup_shadow = shadow;
    }
    style.visuals = v;
    // kaydırma çubuğu içeriğin üstüne binmesin
    style.spacing.scroll.floating_allocated_width = SCROLL_GUTTER;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(if p.classic { 12.0 } else { 18.0 });
    use egui::TextStyle;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Heading, bold(17.0));
    ctx.set_style(style);
}

pub fn darken(c: Color32, f: f32) -> Color32 {
    Color32::from_rgb(
        (c.r() as f32 * f) as u8,
        (c.g() as f32 * f) as u8,
        (c.b() as f32 * f) as u8,
    )
}

/// Doğrusal karışım; saydam renklerde de doğru (kanallar önceden çarpılmış)
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Rengi `t` (0..1) kadar opak yap
pub fn fade(c: Color32, t: f32) -> Color32 {
    c.gamma_multiply(t.clamp(0.0, 1.0))
}

pub fn rgb_u32(c: Color32) -> u32 {
    ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | c.b() as u32
}

pub fn from_u32(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_keeps_alpha() {
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.0), Color32::BLACK);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 1.0), Color32::WHITE);
        let half = mix(Color32::TRANSPARENT, Color32::WHITE, 0.5);
        assert_eq!((half.r(), half.a()), (128, 128));
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 7.0), Color32::WHITE);
    }

    #[test]
    fn popups_are_opaque_and_text_readable_in_every_look() {
        for look in Look::ALL {
            for dark in [true, false] {
                for ambient in [true, false] {
                    let pal = match (look, dark) {
                        (Look::Classic, true) => classic_dark(ORANGE),
                        (Look::Classic, false) => classic_light(ORANGE),
                        _ => soft(look, dark, ORANGE, ambient),
                    };
                    assert_eq!(pal.popup.a(), 255, "{look:?}");
                    assert_eq!(pal.bg.a(), 255, "{look:?}");
                    assert!(
                        (luma(pal.text) - luma(pal.popup)).abs() > 150.0,
                        "{look:?} {dark}"
                    );
                    assert!(
                        (luma(pal.secondary) - luma(pal.popup)).abs() > 80.0,
                        "{look:?} {dark}"
                    );
                }
            }
        }
    }

    #[test]
    fn text_on_bright_accent_is_dark() {
        let yellow = Color32::from_rgb(255, 200, 40);
        assert!(luma(soft(Look::Cloud, true, yellow, true).on_accent) < 60.0);
        assert_eq!(soft(Look::Cloud, true, ORANGE, true).on_accent, Color32::WHITE);
    }
}
