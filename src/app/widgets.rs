//! Rust, app/widgets.rs, ortak çizim yardımcıları — kapak, gradyan, tek satır metin, hap düğme, görselleştirici çizimleri

use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{
    self, pos2, vec2, Color32, FontId, Painter, Rect, Response, RichText, Sense, TextureId, Ui,
};
use std::sync::Arc;

pub fn placeholder(seed: u64) -> Color32 {
    Color32::from_rgb(
        90 + (seed % 120) as u8,
        60 + ((seed >> 8) % 90) as u8,
        90 + ((seed >> 16) % 120) as u8,
    )
}

/// Dikey gradyan (üst → alt)
pub fn vgradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.right_bottom(), bottom);
    mesh.colored_vertex(r.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}

/// Çapraz gradyan (sol üst → sağ alt)
pub fn dgradient(p: &Painter, r: Rect, a: Color32, b: Color32) {
    let mid = theme::mix(a, b, 0.5);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), a);
    mesh.colored_vertex(r.right_top(), mid);
    mesh.colored_vertex(r.right_bottom(), b);
    mesh.colored_vertex(r.left_bottom(), mid);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}

/// Kapak resmi; yoksa renkli yer tutucu. `round` → daire (sanatçılar)
pub fn art(ui: &Ui, rect: Rect, tex: Option<TextureId>, seed: u64, rounding: f32, round: bool) {
    let r = if round { rect.width() / 2.0 } else { rounding };
    match tex {
        Some(t) => {
            egui::Image::new((t, rect.size())).rounding(r).paint_at(ui, rect);
        }
        None => {
            let a = placeholder(seed);
            if round {
                ui.painter()
                    .circle_filled(rect.center(), rect.width() / 2.0, theme::darken(a, 0.7));
            } else {
                ui.painter().rect_filled(rect, r, theme::darken(a, 0.7));
            }
        }
    }
}

/// Özel kapaklar: beğenilenler (kalp), akış, arama
pub fn special_art(p: &Painter, rect: Rect, icon: Icon, rounding: f32) {
    let pal = theme::p();
    let mut mesh_rect = rect;
    mesh_rect.min.y += 0.0;
    p.rect_filled(rect, rounding, theme::darken(pal.accent, 0.55));
    dgradient(
        p,
        rect.shrink(0.5),
        theme::mix(pal.accent, Color32::WHITE, 0.15),
        theme::darken(pal.accent, 0.45),
    );
    let s = rect.width() * 0.42;
    icons::paint(
        p,
        icon,
        Rect::from_center_size(rect.center(), vec2(s, s)),
        Color32::WHITE,
    );
}

/// Tek satır, taşarsa "…" ile kesilen metin
pub fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(font, color));
    job.wrap.max_width = max_w.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.fonts(|f| f.layout_job(job))
}

/// Hap biçimli düğme (Spotify tarzı)
pub fn pill(ui: &mut Ui, text: &str, primary: bool) -> Response {
    let p = theme::p();
    let (fill, fg) = if primary {
        (p.text, p.bg)
    } else {
        (Color32::TRANSPARENT, p.text)
    };
    let btn = egui::Button::new(RichText::new(text).font(theme::bold(13.0)).color(fg))
        .fill(fill)
        .stroke(if primary {
            egui::Stroke::NONE
        } else {
            egui::Stroke::new(1.0, p.faint)
        })
        .rounding(16.0)
        .min_size(vec2(0.0, 32.0));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Seçilebilir küçük hap (filtre çipleri)
pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let p = theme::p();
    let (fill, fg) = if selected {
        (p.text, p.bg)
    } else {
        (p.surface, p.text)
    };
    let btn = egui::Button::new(RichText::new(text).size(13.0).color(fg))
        .fill(fill)
        .rounding(16.0)
        .min_size(vec2(0.0, 30.0));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Spektrum çubukları (alttan yukarı), `values` 0..1
pub fn draw_spectrum(p: &Painter, rect: Rect, values: &[f32], color: Color32, gap: f32) {
    if values.is_empty() {
        return;
    }
    let n = values.len() as f32;
    let bw = ((rect.width() - gap * (n - 1.0)) / n).max(1.0);
    for (i, v) in values.iter().enumerate() {
        let x = rect.left() + i as f32 * (bw + gap);
        let hgt = (v.clamp(0.0, 1.0) * rect.height()).max(1.5);
        let bar = Rect::from_min_max(pos2(x, rect.bottom() - hgt), pos2(x + bw, rect.bottom()));
        p.rect_filled(bar, (bw * 0.3).min(3.0), color);
    }
}

/// Osiloskop (dalga biçimi) çizgisi
pub fn draw_scope(p: &Painter, rect: Rect, samples: &[f32], color: Color32, width: f32) {
    if samples.len() < 2 {
        return;
    }
    let step = (samples.len() as f32 / rect.width().max(1.0)).max(1.0);
    let cy = rect.center().y;
    let mut pts = Vec::with_capacity(rect.width() as usize + 1);
    let mut x = 0.0f32;
    while (x as usize) < samples.len() {
        let s = samples[x as usize].clamp(-1.0, 1.0);
        let px = rect.left() + (x / samples.len() as f32) * rect.width();
        pts.push(pos2(px, cy - s * rect.height() * 0.48));
        x += step;
    }
    p.add(egui::Shape::line(pts, egui::Stroke::new(width, color)));
}

/// Satır içinde tıklanabilir ikon alanı (satırın kendi tıklamasından önce yakalanır)
pub fn hit_icon(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    icon: Icon,
    color: Color32,
    hover: Color32,
) -> Response {
    let r = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    icons::paint(
        ui.painter(),
        icon,
        rect.shrink(rect.width() * 0.22),
        if r.hovered() { hover } else { color },
    );
    r
}

/// "Şimdi çalıyor" için hareketli çubuklar
pub fn eq_bars(p: &Painter, rect: Rect, t: f64, color: Color32, animate: bool) {
    for i in 0..3 {
        let phase = t * 6.0 + i as f64 * 1.7;
        let h = if animate {
            0.35 + 0.65 * ((phase.sin() * 0.5 + 0.5) as f32)
        } else {
            0.4
        };
        let x = rect.left() + rect.width() * (0.12 + 0.3 * i as f32);
        let bar = Rect::from_min_max(
            pos2(x, rect.bottom() - rect.height() * h),
            pos2(x + rect.width() * 0.2, rect.bottom()),
        );
        p.rect_filled(bar, 1.0, color);
    }
}
