//! Rust, theme.rs, ekrandaki renkler (tema + koyu/açık + vurgu rengi), yumuşak tema geçişi, köşe yuvarlaklığı ve
//! kalın yazı tipi. Temaların renk tabloları themes.rs'te.

use crate::themes::{Chosen, Tones};
use eframe::egui::{self, Color32, FontFamily, FontId, Stroke};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

/// Sayfanın arkasında ne var
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Behind {
    /// düz zemin
    Flat,
    /// temanın köşelerden yayılan ışıkları
    Glow,
    /// çalan parçanın bulanık kapağı
    Cover,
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
    /// temanın arka plan ışıkları
    pub glow: [Color32; 3],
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
        glow: [Color32::from_rgb(18, 18, 18); 3],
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
        secondary: Color32::from_rgb(112, 112, 112),
        faint: Color32::from_rgb(190, 190, 190),
        outline: Color32::from_rgb(229, 229, 229),
        accent,
        on_accent: Color32::from_rgb(255, 255, 255),
        glow: [Color32::from_rgb(255, 255, 255); 3],
    }
}

/// Yumuşak temalar. Zemin düzken yüzeyler temanın kendi renkleridir; arkada ışık ya da kapak varken yazı renginden ince
/// saydam katmanlara dönüşür, böylece alttaki renk süzülür ama tema tonunu korur.
fn soft(dark: bool, tones: &Tones, accent: Option<Color32>, behind: Behind) -> Palette {
    let [bg, panel, card, raised, popup, text, sub, faint, own_accent, g1, g2, g3] = tones.map(from_u32);
    let accent = accent.unwrap_or(own_accent);
    let hi = mix(raised, text, if dark { 0.13 } else { 0.09 });
    let base = Palette {
        dark,
        classic: false,
        bg,
        page: bg,
        header: panel,
        header_text: text,
        header_sub: sub,
        header_field: raised,
        card,
        surface: raised,
        surface_hi: hi,
        popup,
        bar: panel,
        text,
        secondary: sub,
        faint,
        outline: mix(raised, text, 0.08),
        accent,
        on_accent: ink_on(accent),
        glow: [g1, g2, g3],
    };
    if behind == Behind::Flat {
        return base;
    }
    let cover = behind == Behind::Cover;
    if dark {
        Palette {
            page: Color32::TRANSPARENT,
            header: film(panel, if cover { 116 } else { 150 }),
            header_field: film(text, 26),
            card: film(text, 14),
            surface: film(text, 25),
            surface_hi: film(text, 44),
            bar: film(panel, if cover { 158 } else { 190 }),
            outline: film(text, 26),
            ..base
        }
    } else {
        Palette {
            page: Color32::TRANSPARENT,
            header: film(panel, 205),
            header_field: film(text, 18),
            card: film(popup, 150),
            surface: film(text, 17),
            surface_hi: film(text, 32),
            bar: film(panel, 214),
            outline: film(text, 24),
            ..base
        }
    }
}

/// Arka plan ışıklarının zemine karışma oranı
pub fn glow_strength(dark: bool) -> f32 {
    if dark {
        0.30
    } else {
        0.55
    }
}

/// Dolu bir düğmenin üstündeki yazı: renk açıksa koyu, koyuysa beyaz
pub fn ink_on(c: Color32) -> Color32 {
    if contrast(c, Color32::WHITE) >= 2.6 {
        Color32::WHITE
    } else {
        Color32::from_rgb(20, 20, 24)
    }
}

pub fn build(c: &Chosen, accent: Option<Color32>, behind: Behind) -> Palette {
    match (c.classic, c.dark) {
        (true, true) => classic_dark(accent.unwrap_or(ORANGE)),
        (true, false) => classic_light(accent.unwrap_or(ORANGE)),
        _ => soft(c.dark, &c.tones, accent, behind),
    }
}

/// İki rengin karşıtlığı (WCAG, 1..21)
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let rel = |c: Color32| {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (x, y) = (rel(a), rel(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Saydam bir rengin opak bir zemin üstündeki hali
pub fn over(bottom: Color32, top: Color32) -> Color32 {
    let k = 255 - top.a() as u16;
    // Color32 alfa ile çarpılmış saklanır
    let c = |b: u8, t: u8| (t as u16 + (b as u16 * k + 127) / 255).min(255) as u8;
    Color32::from_rgb(
        c(bottom.r(), top.r()),
        c(bottom.g(), top.g()),
        c(bottom.b(), top.b()),
    )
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
/// Süren tema geçişi (eski renkler, yeni renkler, başlangıç)
static CHANGE: Mutex<Option<(Palette, Palette, Instant)>> = Mutex::new(None);
static READY: AtomicBool = AtomicBool::new(false);
static HAS_BOLD: AtomicBool = AtomicBool::new(false);
const CHANGE_TIME: Duration = Duration::from_millis(220);

pub fn p() -> Palette {
    *PALETTE.read().unwrap()
}

/// Yeni renklere geç. Uygulama açılırken hemen, sonra kısa bir yumuşak geçişle (`tick`).
pub fn set(ctx: &egui::Context, to: Palette) {
    let is_dark = to.dark;
    let from = p();
    if READY.swap(true, Ordering::Relaxed) {
        *CHANGE.lock().unwrap() = Some((from, to, Instant::now()));
        ctx.request_repaint();
    } else {
        *PALETTE.write().unwrap() = to;
    }
    // egui 0.29 sistem temasını kendisi izleyip stili değiştirebilir; bizim paletimiz geçerli olsun
    ctx.set_theme(if is_dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    apply_visuals(ctx, &p());
}

/// Renkler şu an değişiyor mu
pub fn changing() -> bool {
    CHANGE.lock().unwrap().is_some()
}

/// Tema geçişini ilerlet (her karede); sürüyorsa `true`
pub fn tick(ctx: &egui::Context) -> bool {
    let mut change = CHANGE.lock().unwrap();
    let Some((from, to, start)) = change.as_ref() else {
        return false;
    };
    let t = (start.elapsed().as_secs_f32() / CHANGE_TIME.as_secs_f32()).min(1.0);
    let now = blend(from, to, t * t * (3.0 - 2.0 * t));
    if t >= 1.0 {
        *change = None;
    }
    *PALETTE.write().unwrap() = now;
    apply_visuals(ctx, &now);
    ctx.request_repaint();
    true
}

fn blend(a: &Palette, b: &Palette, t: f32) -> Palette {
    if t >= 1.0 {
        return *b;
    }
    let m = |x: Color32, y: Color32| mix(x, y, t);
    Palette {
        dark: b.dark,
        classic: b.classic,
        bg: m(a.bg, b.bg),
        page: m(a.page, b.page),
        header: m(a.header, b.header),
        header_text: m(a.header_text, b.header_text),
        header_sub: m(a.header_sub, b.header_sub),
        header_field: m(a.header_field, b.header_field),
        card: m(a.card, b.card),
        surface: m(a.surface, b.surface),
        surface_hi: m(a.surface_hi, b.surface_hi),
        popup: m(a.popup, b.popup),
        bar: m(a.bar, b.bar),
        text: m(a.text, b.text),
        secondary: m(a.secondary, b.secondary),
        faint: m(a.faint, b.faint),
        outline: m(a.outline, b.outline),
        accent: m(a.accent, b.accent),
        on_accent: m(a.on_accent, b.on_accent),
        glow: std::array::from_fn(|k| m(a.glow[k], b.glow[k])),
    }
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

/// Bir rengin saydam katmanı. egui ekranda gamma uzayında karıştırır; `from_white_alpha` ve `from_rgba_unmultiplied`
/// ise doğrusal uzayda çarpar, o yüzden düşük alfada istenenden çok daha parlak (sütlü) çıkar. Burada düz çarpılır.
pub fn film(c: Color32, a: u8) -> Color32 {
    let m = |v: u8| ((v as u16 * a as u16 + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(m(c.r()), m(c.g()), m(c.b()), a)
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
    fn film_lands_between_the_two_colours() {
        let bg = Color32::from_rgb(20, 20, 30);
        assert_eq!(film(Color32::WHITE, 255), Color32::WHITE);
        assert_eq!(film(Color32::WHITE, 0), Color32::TRANSPARENT);
        assert_eq!(over(bg, film(Color32::WHITE, 0)), bg);
        for a in [14u8, 25, 44, 120] {
            let want = mix(bg, Color32::WHITE, a as f32 / 255.0);
            let got = over(bg, film(Color32::WHITE, a));
            assert!(
                (want.r() as i32 - got.r() as i32).abs() <= 1,
                "{a}: {want:?} {got:?}"
            );
        }
    }

    #[test]
    fn mix_keeps_alpha() {
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.0), Color32::BLACK);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 1.0), Color32::WHITE);
        let half = mix(Color32::TRANSPARENT, Color32::WHITE, 0.5);
        assert_eq!((half.r(), half.a()), (128, 128));
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 7.0), Color32::WHITE);
    }

    #[test]
    fn popups_are_opaque_and_film_layers_stay_readable() {
        for t in &crate::themes::THEMES {
            for dark in [true, false] {
                let c = crate::themes::choose(t.id, &[], dark);
                for behind in [Behind::Flat, Behind::Glow, Behind::Cover] {
                    let pal = build(&c, None, behind);
                    assert_eq!((pal.popup.a(), pal.bg.a()), (255, 255), "{}", t.id);
                    // saydam katman zeminin üstüne binince yazı hâlâ okunuyor mu
                    let over = |top: Color32| {
                        let k = 1.0 - top.a() as f32 / 255.0;
                        let f = |t: u8, b: u8| (t as f32 + b as f32 * k).min(255.0) as u8;
                        Color32::from_rgb(
                            f(top.r(), pal.bg.r()),
                            f(top.g(), pal.bg.g()),
                            f(top.b(), pal.bg.b()),
                        )
                    };
                    for layer in [pal.card, pal.surface, pal.bar] {
                        let got = contrast(pal.text, over(layer));
                        assert!(got > 5.5, "{} {dark} {behind:?}: {got:.1}", t.id);
                    }
                    let got = contrast(pal.header_text, over(pal.header));
                    assert!(got > 5.5, "{} {dark} {behind:?} üst çubuk: {got:.1}", t.id);
                }
            }
        }
    }

    #[test]
    fn text_on_bright_accent_is_dark() {
        assert!(luma(ink_on(Color32::from_rgb(255, 200, 40))) < 60.0);
        assert_eq!(ink_on(ORANGE), Color32::WHITE);
    }

    #[test]
    fn change_ends_on_the_new_colours() {
        let (a, b) = (classic_dark(ORANGE), classic_light(ORANGE));
        assert_eq!(blend(&a, &b, 1.0).bg, b.bg);
        assert_eq!(blend(&a, &b, 0.0).bg, a.bg);
    }
}
