//! Rust, theme.rs, renk paleti (koyu/açık + vurgu rengi) ve kalın yazı tipi

use eframe::egui::{self, Color32, FontFamily, FontId, Stroke};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// sayfa zemini
    pub bg: Color32,
    /// üst çubuk (SoundCloud'da açık temada da koyu)
    pub header: Color32,
    pub header_text: Color32,
    pub header_sub: Color32,
    pub header_field: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub surface: Color32,
    pub surface_hi: Color32,
    /// alt oynatıcı çubuğu
    pub bar: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub faint: Color32,
    pub outline: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub error: Color32,
}

const fn dark(accent: Color32) -> Palette {
    Palette {
        dark: true,
        bg: Color32::from_rgb(18, 18, 18),
        header: Color32::from_rgb(18, 18, 18),
        header_text: Color32::from_rgb(255, 255, 255),
        header_sub: Color32::from_rgb(170, 170, 170),
        header_field: Color32::from_rgb(48, 48, 48),
        sidebar: Color32::from_rgb(18, 18, 18),
        card: Color32::from_rgb(26, 26, 26),
        surface: Color32::from_rgb(38, 38, 38),
        surface_hi: Color32::from_rgb(52, 52, 52),
        bar: Color32::from_rgb(28, 28, 28),
        text: Color32::from_rgb(255, 255, 255),
        secondary: Color32::from_rgb(153, 153, 153),
        faint: Color32::from_rgb(96, 96, 96),
        outline: Color32::from_rgb(48, 48, 48),
        accent,
        on_accent: Color32::from_rgb(255, 255, 255),
        error: Color32::from_rgb(255, 110, 90),
    }
}

const fn light(accent: Color32) -> Palette {
    Palette {
        dark: false,
        bg: Color32::from_rgb(255, 255, 255),
        header: Color32::from_rgb(51, 51, 51),
        header_text: Color32::from_rgb(255, 255, 255),
        header_sub: Color32::from_rgb(204, 204, 204),
        header_field: Color32::from_rgb(229, 229, 229),
        sidebar: Color32::from_rgb(255, 255, 255),
        card: Color32::from_rgb(248, 248, 248),
        surface: Color32::from_rgb(242, 242, 242),
        surface_hi: Color32::from_rgb(229, 229, 229),
        bar: Color32::from_rgb(242, 242, 242),
        text: Color32::from_rgb(34, 34, 34),
        secondary: Color32::from_rgb(153, 153, 153),
        faint: Color32::from_rgb(190, 190, 190),
        outline: Color32::from_rgb(229, 229, 229),
        accent,
        on_accent: Color32::from_rgb(255, 255, 255),
        error: Color32::from_rgb(200, 40, 30),
    }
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

static PALETTE: RwLock<Palette> = RwLock::new(dark(ORANGE));
static HAS_BOLD: AtomicBool = AtomicBool::new(false);

pub fn p() -> Palette {
    *PALETTE.read().unwrap()
}

pub fn set(ctx: &egui::Context, is_dark: bool, accent: Color32) {
    let pal = if is_dark { dark(accent) } else { light(accent) };
    *PALETTE.write().unwrap() = pal;
    // egui 0.29 sistem temasını kendisi izleyip stili değiştirebilir; bizim paletimiz geçerli olsun
    ctx.set_theme(if is_dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    apply_visuals(ctx, &pal);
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
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(1.0_f32, p.outline);
    v.extreme_bg_color = p.surface;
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
    v.window_rounding = egui::Rounding::same(10.0);
    v.menu_rounding = egui::Rounding::same(6.0);
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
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
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(22.0));
    ctx.set_style(style);
}

pub fn darken(c: Color32, f: f32) -> Color32 {
    Color32::from_rgb(
        (c.r() as f32 * f) as u8,
        (c.g() as f32 * f) as u8,
        (c.b() as f32 * f) as u8,
    )
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn rgb_u32(c: Color32) -> u32 {
    ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | c.b() as u32
}

pub fn from_u32(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
