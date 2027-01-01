//! Rust, app/widgets.rs, ortak çizim yardımcıları — kapak, gradyan, tek satır metin, hap düğme, cam panel, seçim çipi,
//! görselleştirici çizimleri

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

/// Köşeleri yuvarlatılmış dikdörtgenin çevresi (saat yönünde), gradyan ve kırpma için
fn round_outline(r: Rect, rad: f32) -> Vec<egui::Pos2> {
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0);
    if rad < 0.5 {
        return vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    }
    let mut pts = Vec::with_capacity(28);
    for (c, from) in [
        (pos2(r.left() + rad, r.top() + rad), 180.0f32),
        (pos2(r.right() - rad, r.top() + rad), 270.0),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), 90.0),
    ] {
        for k in 0..=6 {
            let a = (from + 15.0 * k as f32).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * rad);
        }
    }
    pts
}

/// Yuvarlak köşeli alanı konuma göre renklendirerek doldurur
pub fn shaded(p: &Painter, r: Rect, rad: f32, color: impl Fn(f32, f32) -> Color32) {
    let at = |q: egui::Pos2| {
        color(
            ((q.x - r.left()) / r.width().max(1.0)).clamp(0.0, 1.0),
            ((q.y - r.top()) / r.height().max(1.0)).clamp(0.0, 1.0),
        )
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.center(), at(r.center()));
    let pts = round_outline(r, rad);
    for q in &pts {
        mesh.colored_vertex(*q, at(*q));
    }
    let n = pts.len() as u32;
    for k in 0..n {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Yuvarlak köşeli resim (ya da düz renk), `pivot` çevresinde `angle` radyan dönmüş
pub fn tilted(
    p: &Painter,
    r: Rect,
    rad: f32,
    tex: Option<TextureId>,
    tint: Color32,
    pivot: egui::Pos2,
    angle: f32,
) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    let rot = egui::emath::Rot2::from_angle(angle);
    let turn = |q: egui::Pos2| pivot + rot * (q - pivot);
    let uv = |q: egui::Pos2| match tex {
        Some(_) => pos2((q.x - r.left()) / r.width(), (q.y - r.top()) / r.height()),
        None => WHITE_UV,
    };
    let mut mesh = Mesh {
        texture_id: tex.unwrap_or_default(),
        ..Mesh::default()
    };
    let mut put = |q: egui::Pos2, at: egui::Pos2, color| {
        mesh.vertices.push(Vertex {
            pos: turn(at),
            uv: uv(q),
            color,
        });
    };
    let edge = round_outline(r, rad);
    let n = edge.len() as u32;
    put(r.center(), r.center(), tint);
    for q in &edge {
        put(*q, *q, tint);
    }
    // kenarda bir piksellik yumuşatma
    for q in &edge {
        put(*q, *q + (*q - r.center()).normalized(), Color32::TRANSPARENT);
    }
    for k in 0..n {
        let next = (k + 1) % n;
        let (a, b) = (1 + k, 1 + next);
        mesh.add_triangle(0, a, b);
        mesh.add_triangle(a, b, a + n);
        mesh.add_triangle(b, a + n, b + n);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Dikey gradyan (üst → alt)
pub fn vgradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    shaded(p, r, 0.0, |_, y| theme::mix(top, bottom, y));
}

/// Çapraz gradyan (sol üst → sağ alt); köşeler görünüme göre yuvarlanır
pub fn dgradient(p: &Painter, r: Rect, a: Color32, b: Color32) {
    shaded(p, r, theme::r(0.0, 14.0), |x, y| theme::mix(a, b, (x + y) / 2.0));
}

/// Ana sayfa şeridinde ne yapıldı
pub enum Strip {
    Open,
    Hide,
}

/// Ana sayfanın üstündeki haber şeridi: tıklayınca açılır, sağdaki düğmeyle gizlenir
pub fn strip(ui: &mut Ui, [a, b]: [Color32; 2], title: &str, text: &str) -> Option<Strip> {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 78.0), Sense::click());
    dgradient(ui.painter(), r, a, b);
    let ink = theme::ink_on(theme::mix(a, b, 0.4));
    ui.painter().text(
        pos2(r.left() + 22.0, r.top() + 17.0),
        egui::Align2::LEFT_TOP,
        title,
        theme::bold(21.0),
        ink,
    );
    ui.painter().text(
        pos2(r.left() + 22.0, r.top() + 46.0),
        egui::Align2::LEFT_TOP,
        text,
        theme::regular(14.0),
        theme::fade(ink, 0.85),
    );
    icons::paint(
        ui.painter(),
        Icon::Forward,
        Rect::from_center_size(pos2(r.right() - 62.0, r.center().y), vec2(15.0, 15.0)),
        ink,
    );
    let x = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), vec2(28.0, 28.0));
    let close = ui
        .interact(x, resp.id.with("x"), Sense::click())
        .on_hover_text(t!("Gizle", "Hide"));
    if close.hovered() {
        ui.painter().circle_filled(x.center(), 14.0, theme::film(ink, 40));
    }
    icons::paint(ui.painter(), Icon::Close, x.shrink(9.0), theme::fade(ink, 0.8));
    ui.add_space(24.0);
    if close.clicked() {
        Some(Strip::Hide)
    } else {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
            .then_some(Strip::Open)
    }
}

/// Yumuşak gölge
pub fn shadow(p: &Painter, r: Rect, rad: f32, blur: f32, alpha: u8) {
    p.add(
        egui::epaint::Shadow {
            offset: vec2(0.0, blur * 0.3),
            blur,
            spread: 0.0,
            color: Color32::from_black_alpha(alpha),
        }
        .as_shape(r, egui::Rounding::same(rad)),
    );
}

/// Kapağın köşe yuvarlaklığı: klasikte verilen değer, diğer görünümlerde boyutla orantılı
pub fn art_radius(rect: Rect, flat: f32) -> f32 {
    theme::r(flat, (rect.width() * 0.05).clamp(4.0, 14.0).max(flat))
}

/// Kapak resmi; yoksa renkli yer tutucu. `round` → daire (sanatçılar)
pub fn art(ui: &Ui, rect: Rect, tex: Option<TextureId>, seed: u64, rounding: f32, round: bool) {
    let r = if round {
        rect.width() / 2.0
    } else {
        art_radius(rect, rounding)
    };
    match tex {
        Some(t) => {
            egui::Image::new((t, rect.size())).rounding(r).paint_at(ui, rect);
        }
        None => {
            let a = theme::darken(placeholder(seed), 0.7);
            if round {
                ui.painter().circle_filled(rect.center(), rect.width() / 2.0, a);
            } else {
                shaded(ui.painter(), rect, r, |x, y| {
                    theme::mix(a, theme::darken(a, 0.55), (x + y) / 2.0)
                });
            }
        }
    }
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

/// Üstünde durulan uzun adın `t`. saniyede ne kadar kaydığı: baştayken bekler, sonuna gider, bekler, çabucak döner
fn slid(t: f32, far: f32) -> f32 {
    const WAIT: f32 = 0.6;
    const REST: f32 = 1.3;
    let (go, back) = (far / 42.0, far / 170.0);
    let t = t % (WAIT + go + REST + back);
    let ease = |k: f32| k * k * (3.0 - 2.0 * k);
    if t < WAIT {
        0.0
    } else if t < WAIT + go {
        far * (t - WAIT) / go
    } else if t < WAIT + go + REST {
        far
    } else {
        far * (1.0 - ease((t - WAIT - go - REST) / back))
    }
}

/// Tek satır yazı çizer, kapladığı alanı döndürür. Sığmıyorsa "…" ile kesilir; `hov` iken kayarak tamamı okunur
pub fn sliding(
    ui: &Ui,
    at: egui::Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
    hov: bool,
) -> Rect {
    let cut = one_line(ui, text, font.clone(), color, max_w);
    let r = Rect::from_min_size(at, cut.size());
    if !hov || !cut.elided {
        ui.painter().galley(at, cut, color);
        return r;
    }
    let full = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let r = Rect::from_min_size(at, vec2(max_w, full.size().y));
    let now = ui.input(|i| i.time);
    // ne zamandır üstünde: (başladığı an, son görüldüğü an)
    let id = egui::Id::new(("sliding", text));
    let from = ui.data_mut(|d| {
        let s = d.get_temp_mut_or_insert_with(id, || (now, now));
        if now - s.1 > 0.4 {
            s.0 = now;
        }
        s.1 = now;
        s.0
    });
    let x = slid((now - from) as f32, full.size().x - max_w);
    let q = ui
        .painter()
        .with_clip_rect(r.expand2(vec2(0.0, 2.0)).intersect(ui.clip_rect()));
    q.galley(at - vec2(x, 0.0), full, color);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(16));
    r
}

/// Hap biçimli düğme
pub fn pill(ui: &mut Ui, text: &str, primary: bool) -> Response {
    let p = theme::p();
    let (fill, fg) = if primary {
        (p.text, p.bg)
    } else if p.classic {
        (Color32::TRANSPARENT, p.text)
    } else {
        (p.surface, p.text)
    };
    let btn = egui::Button::new(RichText::new(text).font(theme::bold(13.0)).color(fg))
        .fill(fill)
        .stroke(if primary || !p.classic {
            egui::Stroke::NONE
        } else {
            egui::Stroke::new(1.0_f32, p.faint)
        })
        .rounding(16.0)
        .min_size(vec2(0.0, 32.0));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Vurgu renginde dolu ana düğme
pub fn accent_button(ui: &mut Ui, text: &str) -> Response {
    let p = theme::p();
    let btn = egui::Button::new(RichText::new(text).font(theme::bold(13.0)).color(p.on_accent))
        .fill(p.accent)
        .stroke(egui::Stroke::NONE)
        .rounding(theme::r(4.0, 16.0))
        .min_size(vec2(0.0, 32.0));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Seçilebilir küçük çip (ruh hali, sekme, hazır ayar)
pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let p = theme::p();
    let fg = if selected { p.bg } else { p.text };
    let g = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::bold(13.0), fg);
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(26.0, 14.0), Sense::click());
    let rad = theme::r(4.0, r.height() / 2.0);
    let fill = if selected {
        p.text
    } else if resp.hovered() {
        p.surface_hi
    } else {
        p.surface
    };
    ui.painter().rect_filled(r, rad, fill);
    ui.painter().galley(r.center() - g.size() / 2.0, g, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Verilen yükseklikte, öğeleri dikeyde ortalanan satır
pub fn hrow<R>(ui: &mut Ui, h: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let size = vec2(ui.available_width(), h);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        add(ui)
    })
    .inner
}

/// Aç/kapa anahtarı
pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let p = theme::p();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    ui.painter()
        .rect_filled(rect, 12.0, theme::mix(p.faint, p.accent, t));
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Müstehcen söz işareti; kapladığı genişliği döndürür
pub fn explicit_badge(p: &Painter, left_mid: egui::Pos2) -> f32 {
    let pal = theme::p();
    let r = Rect::from_min_size(left_mid - vec2(0.0, 6.5), vec2(13.0, 13.0));
    p.rect_filled(r, 2.0, pal.faint);
    p.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        "E",
        theme::bold(9.0),
        pal.bg,
    );
    r.width() + 5.0
}

/// İçerik üstünde açılan kutu (menü, panel) çerçevesi
pub fn popup_frame() -> egui::Frame {
    let p = theme::p();
    egui::Frame::none()
        .fill(p.popup)
        .stroke(egui::Stroke::new(1.0_f32, p.outline))
        .rounding(theme::r(4.0, 14.0))
        .shadow(egui::epaint::Shadow {
            offset: vec2(0.0, 8.0),
            blur: 28.0,
            spread: 0.0,
            color: Color32::from_black_alpha(if p.dark { 130 } else { 60 }),
        })
}

/// Açık bir pencere ya da panel bu alana değiyor mu (`me` sayılmaz)? Balonlar onların üstüne binmesin
pub fn covered(ctx: &egui::Context, r: Rect, me: egui::Id) -> bool {
    use egui::Order;
    ctx.memory(|m| {
        m.areas().visible_layer_ids().iter().any(|l| {
            l.id != me
                && matches!(l.order, Order::Middle | Order::Foreground)
                && m.area_rect(l.id).is_some_and(|a| a.intersects(r))
        })
    })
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
