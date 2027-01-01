//! Rust, app/looks.rs, "Şimdi çalıyor"un görünümleri — dönen plak (tutup çevirince gerçek plak gibi sararsın), kapağın
//! bütün pencereyi kapladığı poster ve yalnızca sözler. Bu görünümlerde ve tam ekranda fare durunca düğmeler kaybolur.

use super::lyricsview::LyrState;
use super::now::NowTab;
use super::playerbar::bar_h;
use super::widgets::{self, one_line};
use super::App;
use crate::lyrics;
use crate::sc::Track;
use crate::scratch::Scratch;
use crate::settings::NowLook;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{
    self, epaint, pos2, vec2, Align, Align2, Color32, CursorIcon, Layout, Mesh, Pos2, Rect, Sense, Shape,
    Stroke,
};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Fare bu kadar durunca düğmeler kaybolur
const REST: Duration = Duration::from_millis(2600);
/// 33⅓ devir: tur/sn ve bir turun parçadaki karşılığı, sn
const TURNS: f32 = 100.0 / 3.0 / 60.0;
const TURN_S: f32 = 1.0 / TURNS;

pub(super) const LOOKS: [NowLook; 4] = [NowLook::Cover, NowLook::Record, NowLook::Poster, NowLook::Lyrics];

pub(super) fn look_name(l: NowLook) -> &'static str {
    match l {
        NowLook::Cover => t!("Kapak", "Cover"),
        NowLook::Record => t!("Plak", "Record"),
        NowLook::Poster => t!("Poster", "Poster"),
        NowLook::Lyrics => t!("Sözler", "Lyrics"),
    }
}

/// Dönen plak
#[derive(Default)]
pub(super) struct Turntable {
    angle: f32,
    /// 0 duruyor, 1 tam hızda
    speed: f32,
    /// kolun açısı
    arm: Option<f32>,
    last: Option<Instant>,
    hand: Option<Hand>,
}

/// Plağı tutan fare
struct Hand {
    scratch: Arc<Scratch>,
    /// tutulduğu yer ve şu an, sn
    from: f32,
    at: f32,
    /// farenin plağın ortasına göre açısı ve ne zaman ölçüldüğü
    angle: f32,
    seen: Instant,
    /// tur/sn, yumuşatılmış
    rate: f32,
    /// toplam ne kadar çevrildi, tur
    turned: f32,
}

/// `d` turluk hareket kaç saniye sarar: yavaşken gerçek plak gibi, hızlı çevirince daha uzağa
fn wound(d: f32, rate: f32) -> f32 {
    d * TURN_S * (1.0 + 3.0 * rate * rate).min(16.0)
}

/// İki açı arasındaki en kısa fark
fn turn_of(from: f32, to: f32) -> f32 {
    let d = (to - from).rem_euclid(TAU);
    if d > PI {
        d - TAU
    } else {
        d
    }
}

/// Ortası `c` olan halka; rengi açıya göre
fn ring(p: &egui::Painter, c: Pos2, r0: f32, r1: f32, color: impl Fn(f32) -> Color32) {
    const N: u32 = 96;
    let mut m = Mesh::default();
    for i in 0..=N {
        let a = i as f32 / N as f32 * TAU;
        let d = egui::Vec2::angled(a);
        m.colored_vertex(c + d * r0, color(a));
        m.colored_vertex(c + d * r1, color(a));
        if i < N {
            let k = i * 2;
            m.add_triangle(k, k + 1, k + 2);
            m.add_triangle(k + 1, k + 3, k + 2);
        }
    }
    p.add(Shape::mesh(m));
}

/// Döndürülmüş yuvarlak resim
fn round_image(p: &egui::Painter, tex: egui::TextureId, c: Pos2, r: f32, angle: f32) {
    const N: u32 = 72;
    let mut m = Mesh::with_texture(tex);
    let vert = |pos: Pos2, uv: Pos2| epaint::Vertex {
        pos,
        uv,
        color: Color32::WHITE,
    };
    m.vertices.push(vert(c, pos2(0.5, 0.5)));
    for i in 0..=N {
        let a = i as f32 / N as f32 * TAU;
        let uv = pos2(0.5, 0.5) + egui::Vec2::angled(a - angle) * 0.5;
        m.vertices.push(vert(c + egui::Vec2::angled(a) * r, uv));
        if i < N {
            m.add_triangle(0, i + 1, i + 2);
        }
    }
    p.add(Shape::mesh(m));
}

/// Gölgesi, olukları ve ortasında kapağıyla plak (paylaşım kartında da)
pub(super) fn plate(
    q: &egui::Painter,
    art: Option<egui::TextureId>,
    c: Pos2,
    radius: f32,
    angle: f32,
    accent: Color32,
) {
    let edge = Rect::from_center_size(c, vec2(radius, radius) * 2.0);
    widgets::shadow(q, edge, radius, 70.0, 170);
    q.circle_filled(c, radius, Color32::from_rgb(15, 15, 17));
    q.circle_stroke(c, radius - 0.8, Stroke::new(1.6_f32, Color32::from_gray(52)));
    // oluklar: parçalar arasındaki boşluklar daha koyu
    for k in 0..30u32 {
        let f = 0.4 + 0.555 * k as f32 / 29.0;
        let gap = matches!(k, 7 | 15 | 22);
        let a = if gap { 0 } else { 7 + (k * 37 % 11) as u8 };
        let line = if gap {
            Stroke::new(2.2_f32, Color32::from_rgb(7, 7, 8))
        } else {
            Stroke::new(1.0_f32, Color32::from_white_alpha(a))
        };
        q.circle_stroke(c, radius * f, line);
    }
    // ışık yansıması yerinde durur, oluklardaki izler plakla döner
    let glow = |a: f32| {
        let lobe = |at: f32, w: f32| (1.0 - (turn_of(at, a).abs() / w).min(1.0)).powi(2);
        let v = lobe(-0.95, 0.75) + lobe(2.2, 0.75) + 0.35 * (lobe(0.5, 0.5) + lobe(3.65, 0.5));
        Color32::from_white_alpha((v * 46.0) as u8)
    };
    ring(q, c, radius * 0.38, radius * 0.985, glow);
    let marks = |a: f32| {
        let lobe = |at: f32, w: f32| (1.0 - (turn_of(at + angle, a).abs() / w).min(1.0)).powi(2);
        let v = lobe(0.3, 0.28) + 0.7 * lobe(2.6, 0.2) + 0.5 * lobe(4.4, 0.35);
        Color32::from_white_alpha((v * 17.0) as u8)
    };
    ring(q, c, radius * 0.4, radius * 0.96, marks);
    // ortadaki kapak
    let label = radius * 0.37;
    q.circle_filled(c, label + 2.0, Color32::from_rgb(9, 9, 10));
    match art {
        Some(tex) => round_image(q, tex, c, label, angle),
        None => {
            q.circle_filled(c, label, accent);
            let at = c + egui::Vec2::angled(angle - PI / 2.0) * label * 0.55;
            q.circle_filled(at, label * 0.08, theme::ink_on(accent));
        }
    }
    q.circle_stroke(c, label, Stroke::new(1.0_f32, Color32::from_black_alpha(120)));
    q.circle_filled(c, radius * 0.026, Color32::from_gray(24));
    q.circle_filled(c, radius * 0.016, Color32::from_gray(200));
}

impl App {
    /// Görünümü değiştir ve hatırla
    pub(super) fn set_look(&mut self, look: NowLook) {
        self.now.look = look;
        self.now.moved = Some(Instant::now());
        if look == NowLook::Lyrics {
            self.now.tab = NowTab::Lyrics;
        } else if self.ctx.screen_rect().width() <= super::now::TWO_COLUMNS {
            self.now.cover_only = true; // dar pencerede yan panel plağın yerini kaplardı
        }
        if self.settings.now_look != look {
            self.settings.now_look = look;
            self.save_settings();
        }
    }

    /// Üst çubuktaki görünüm seçici: tek parça, sekmelerle karışmasın
    pub(super) fn look_switch(&mut self, ui: &mut egui::Ui, mid: Pos2) {
        let p = theme::p();
        let names: Vec<_> = LOOKS
            .iter()
            .map(|l| {
                let on = self.now.look == *l;
                let c = if on { p.text } else { p.secondary };
                let font = if on {
                    theme::bold(12.5)
                } else {
                    theme::regular(12.5)
                };
                (
                    *l,
                    on,
                    c,
                    ui.painter().layout_no_wrap(look_name(*l).to_owned(), font, c),
                )
            })
            .collect();
        let pad = 13.0;
        let w: f32 = names.iter().map(|n| n.3.size().x + pad * 2.0).sum();
        let r = Rect::from_center_size(mid, vec2(w + 6.0, 30.0));
        ui.painter().rect_filled(r, 15.0, theme::fade(p.text, 0.08));
        let mut x = r.left() + 3.0;
        for (l, on, c, g) in names {
            let cell = Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(g.size().x + pad * 2.0, 24.0));
            x = cell.right();
            let resp = ui.interact(cell, ui.id().with(("look", l as u8)), Sense::click());
            if on || resp.hovered() {
                let fill = theme::fade(p.text, if on { 0.18 } else { 0.07 });
                ui.painter().rect_filled(cell, 12.0, fill);
            }
            ui.painter().galley(cell.center() - g.size() / 2.0, g, c);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.set_look(l);
            }
        }
    }

    /// Düğmeler ne kadar görünsün, 0..1
    pub(super) fn now_controls(&mut self, ctx: &egui::Context) -> f32 {
        if !self.now.open || self.karaoke.is_some() || self.mini {
            return 1.0;
        }
        let rests = self.now.fullscreen || self.now.look != NowLook::Cover;
        let (moved, at) = ctx.input(|i| {
            let m = i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_down() || !i.events.is_empty();
            (m, i.pointer.latest_pos())
        });
        if moved || self.now.moved.is_none() {
            self.now.moved = Some(Instant::now());
        }
        let screen = ctx.screen_rect();
        // imleç düğmelerin üstünde duruyorsa kaybolmasınlar
        let on_bars = at.is_some_and(|p| p.y < screen.top() + 52.0 || p.y > screen.bottom() - bar_h());
        let busy = self.sound.is_some()
            || self.queue_open
            || self.palette.is_some()
            || self.picker.is_some()
            || self.notice.is_some()
            || ctx.memory(|m| m.any_popup_open());
        let still = self.now.moved.is_some_and(|t| t.elapsed() > REST);
        let hide = rests && still && !on_bars && !busy && self.is_playing();
        if rests && !hide && self.is_playing() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let a = ctx.animate_bool_with_time(egui::Id::new("now_tools"), !hide, 0.3);
        if a < 0.01 {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        a
    }

    // ---------- plak

    /// Dönen plak ve kolu; `r` kare alan
    pub(super) fn record_view(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track) {
        let p = theme::p();
        let side = r.width();
        let c = r.center() - vec2(side * 0.03, 0.0);
        let radius = side * 0.47;
        let playing = self.is_playing();
        let dur = t.duration_ms() as f32 / 1000.0;

        // tutma ve çevirme
        let resp = ui.interact(
            Rect::from_center_size(c, vec2(radius, radius) * 2.0),
            ui.id().with("record"),
            Sense::click_and_drag(),
        );
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let on_disc = pointer.is_some_and(|q| q.distance(c) < radius);
        let now = Instant::now();
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let press = ui.input(|i| i.pointer.press_origin()).unwrap_or(c);
            if press.distance(c) < radius && press.distance(c) > radius * 0.05 {
                self.grab_record((press - c).angle(), now);
            }
        }
        if let (Some(h), Some(q)) = (&mut self.now.disc.hand, pointer) {
            let angle = (q - c).angle();
            let d = turn_of(h.angle, angle) / TAU;
            let dt = now.duration_since(h.seen).as_secs_f32().max(0.001);
            h.rate += ((d / dt).abs() - h.rate) * (1.0 - (-dt * 12.0).exp());
            h.at = (h.at + wound(d, h.rate)).clamp(0.0, (dur - 0.3).max(0.0));
            h.turned += d.abs();
            (h.angle, h.seen) = (angle, now);
            h.scratch.move_to(h.at as f64);
            self.now.disc.angle += d * TAU;
            self.now.disc.speed = 0.0;
            ui.ctx().request_repaint();
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drop_record();
        }
        let held = self.now.disc.hand.is_some();
        if held {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if resp.hovered() && on_disc {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if resp.clicked() && on_disc {
            self.toggle();
        }
        if !held && !ui.input(|i| i.pointer.any_down()) {
            resp.on_hover_text(t!(
                "Tut ve çevir: ileri geri sar  ·  tıkla: çal/duraklat",
                "Grab and spin to seek  ·  click to play/pause"
            ));
        }

        // dönüş: yumuşak kalkış ve duruş
        let disc = &mut self.now.disc;
        let dt = disc
            .last
            .replace(now)
            .map_or(0.0, |l| now.duration_since(l).as_secs_f32().min(0.1));
        if !held {
            let want = if playing { 1.0 } else { 0.0 };
            disc.speed += (want - disc.speed) * (1.0 - (-dt * 4.5).exp());
            disc.angle += TAU * TURNS * disc.speed * self.settings.speed * dt;
        }
        disc.angle = disc.angle.rem_euclid(TAU);
        let (angle, moving) = (disc.angle, held || disc.speed > 0.01);

        let q = ui.painter().clone();
        let small = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
        let big = t.art_url("t500x500").and_then(|u| self.art_tex(&u));
        plate(&q, big.or(small), c, radius, angle, p.accent);

        self.record_arm(&q, r, c, radius, playing || held, dur, dt);
        if let Some(h) = &self.now.disc.hand {
            let d = h.at - h.from;
            let sign = if d < 0.0 { "−" } else { "+" };
            let text = format!(
                "{}   {sign}{}",
                fmt_time((h.at * 1000.0) as u64),
                fmt_time((d.abs() * 1000.0) as u64)
            );
            let g = q.layout_no_wrap(text, theme::bold(16.0), Color32::WHITE);
            let pill = Rect::from_center_size(c + vec2(0.0, radius * 0.68), g.size() + vec2(28.0, 14.0));
            q.rect_filled(pill, pill.height() / 2.0, Color32::from_black_alpha(190));
            q.galley(pill.center() - g.size() / 2.0, g, Color32::WHITE);
        }
        if moving && self.was_focused {
            ui.ctx().request_repaint(); // saniyede 30 kare dönüşte titrek görünür
        }
    }

    /// Plağın kolu: iğne parçanın neresindeyse orada
    fn record_arm(
        &mut self,
        q: &egui::Painter,
        r: Rect,
        c: Pos2,
        radius: f32,
        down: bool,
        dur: f32,
        dt: f32,
    ) {
        let side = r.width();
        let pivot = r.min + vec2(side * 0.945, side * 0.09);
        let len = side * 0.62;
        let to_c = c - pivot;
        let dist = to_c.length();
        // iğnenin `rho` yarıçaplı oluğa değdiği açı
        let at = |rho: f32| {
            let cos = (len * len + dist * dist - rho * rho) / (2.0 * len * dist);
            to_c.angle() - cos.clamp(-1.0, 1.0).acos()
        };
        let pos = match &self.now.disc.hand {
            Some(h) => h.at,
            None => self.pos_ms() as f32 / 1000.0,
        };
        let f = (pos / dur.max(1.0)).clamp(0.0, 1.0);
        let want = if down {
            at(radius * (0.94 - 0.5 * f))
        } else {
            at(radius * 1.2)
        };
        let arm = self.now.disc.arm.get_or_insert(want);
        *arm += (want - *arm) * (1.0 - (-dt * 5.0).exp());
        let dir = egui::Vec2::angled(*arm);
        let side_v = dir.rot90();
        let tip = pivot + dir * len;
        let metal = Color32::from_rgb(206, 208, 214);
        let dark = Color32::from_rgb(88, 90, 98);
        let shade = vec2(side * 0.012, side * 0.016);
        let w = (side * 0.013).max(3.0);
        let elbow = pivot + dir * len * 0.86;
        let head = tip - side_v * side * 0.012;
        q.line_segment(
            [pivot + shade, head + shade],
            Stroke::new(w * 1.4, Color32::from_black_alpha(70)),
        );
        // karşı ağırlık, boru, kafa
        q.line_segment(
            [pivot - dir * side * 0.075, pivot - dir * side * 0.03],
            Stroke::new(w * 2.6, dark),
        );
        q.line_segment([pivot, elbow], Stroke::new(w, metal));
        q.line_segment([elbow, head], Stroke::new(w, metal));
        q.circle_filled(elbow, w * 0.5, metal);
        let back = head - (head - elbow).normalized() * side * 0.055;
        q.line_segment([back, head], Stroke::new(w * 2.3, Color32::from_rgb(34, 35, 40)));
        q.circle_filled(pivot, side * 0.042, dark);
        q.circle_filled(pivot, side * 0.031, Color32::from_rgb(150, 152, 160));
        q.circle_filled(pivot, side * 0.013, Color32::from_rgb(60, 62, 68));
    }

    fn grab_record(&mut self, angle: f32, now: Instant) {
        let ready = !self.loading && self.pstat.gen == self.gen && self.pstat.active;
        if !ready || self.jam_locked() {
            return;
        }
        let at = self.pos_ms() as f32 / 1000.0;
        self.now.disc.hand = Some(Hand {
            scratch: self.player.grab(),
            from: at,
            at,
            angle,
            seen: now,
            rate: 0.0,
            turned: 0.0,
        });
    }

    pub(super) fn record_held(&self) -> bool {
        self.now.disc.hand.is_some()
    }

    /// Plağı bırak: müzik kaldığın yerden sürer
    pub(super) fn drop_record(&mut self) {
        if let Some(h) = self.now.disc.hand.take() {
            self.player.release(Duration::from_secs_f32(h.at.max(0.0)));
        }
    }

    // ---------- poster

    /// Kapak bütün pencerede; çubukların altında kalsın diye arka plan katmanına çizilir
    pub(super) fn poster_back(&mut self, ctx: &egui::Context) {
        let showing = self.now.open && self.now.look == NowLook::Poster && self.karaoke.is_none();
        let Some(t) = self.current().filter(|_| showing).cloned() else {
            return;
        };
        let p = theme::p();
        let full = ctx.screen_rect();
        let q = ctx.layer_painter(egui::LayerId::background());
        let url = t.art_url("t500x500");
        let tint = url.as_deref().and_then(|u| self.art_tint(u)).unwrap_or(p.accent);
        // yazının okunacağı zemin: kapağın renginden, temaya göre koyu ya da açık
        let base = if p.dark {
            theme::mix(tint, Color32::BLACK, 0.8)
        } else {
            theme::mix(tint, Color32::WHITE, 0.82)
        };
        q.rect_filled(full, 0.0, base);
        let small = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
        let tex = url.and_then(|u| self.art_tex(&u)).or(small);
        let wide = full.width() > full.height() * 1.15;
        let side = if wide { full.height() } else { full.width() };
        let side = side.min(full.width() * if wide { 0.72 } else { 1.0 });
        let art = if wide {
            let min = pos2(full.right() - side, full.center().y - side / 2.0);
            Rect::from_min_size(min, vec2(side, side))
        } else {
            Rect::from_min_size(full.min, vec2(side, side))
        };
        match tex {
            Some(tex) => {
                // çok yavaş yaklaşıp uzaklaşır
                let time = ctx.input(|i| i.time) as f32;
                let zoom = if self.settings.ambient_motion {
                    0.022 + 0.02 * (time * 0.13).sin()
                } else {
                    0.0
                };
                let uv = Rect::from_min_max(pos2(zoom, zoom), pos2(1.0 - zoom, 1.0 - zoom));
                q.image(tex, art, uv, Color32::WHITE);
            }
            None => widgets::dgradient(&q, art, widgets::placeholder(t.id), base),
        }
        let clear = theme::fade(base, 0.0);
        let mix = |k: f32| theme::fade(base, k);
        if wide {
            let mut m = Mesh::default();
            // sola doğru zemine karışır
            for (i, (x, k)) in [
                (0.0, 1.0f32),
                (0.14, 0.93),
                (0.36, 0.55),
                (0.62, 0.14),
                (0.9, 0.0),
            ]
            .into_iter()
            .enumerate()
            {
                let x = art.left() - 1.0 + art.width() * x;
                m.colored_vertex(pos2(x, full.top()), mix(k));
                m.colored_vertex(pos2(x, full.bottom()), mix(k));
                if i > 0 {
                    let k = i as u32 * 2;
                    m.add_triangle(k - 2, k - 1, k);
                    m.add_triangle(k - 1, k + 1, k);
                }
            }
            q.add(Shape::mesh(m));
            let low = Rect::from_min_max(pos2(full.left(), full.bottom() - full.height() * 0.3), full.max);
            widgets::vgradient(&q, low, clear, mix(0.8));
        } else {
            let low = Rect::from_min_max(pos2(full.left(), art.bottom() - side * 0.55), art.max);
            widgets::vgradient(&q, low, clear, base);
        }
        let high = Rect::from_min_max(full.min, pos2(full.right(), full.top() + 90.0));
        widgets::vgradient(&q, high, mix(0.55), clear);
        if self.settings.ambient_motion && self.is_playing() && self.was_focused {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    /// Posterin yazıları: dev başlık, sanatçı, söylenen satır; `a`: düğmelerin görünürlüğü
    pub(super) fn poster_text(&mut self, ui: &mut egui::Ui, body: Rect, t: &Track, a: f32) {
        let p = theme::p();
        self.ensure_lyrics();
        let screen = ui.ctx().screen_rect();
        let wide = screen.width() > screen.height() * 1.15;
        let left = body.left() + (body.width() * 0.045).max(28.0);
        let w = if wide {
            body.width() * 0.56
        } else {
            body.right() - left - 28.0
        };
        // sığan en büyük yazı: en çok üç satır, sözcükler bölünmeden; "(slowed + reverb)" gibi ekler altında küçük
        let (_, whole) = t.scrobble_names();
        let cut = whole.find(['(', '[']).filter(|i| *i > 0).unwrap_or(whole.len());
        let (title, extra) = (whole[..cut].trim_end().to_owned(), whole[cut..].trim());
        let longest = title
            .split_whitespace()
            .max_by_key(|s| s.chars().count())
            .unwrap_or("");
        let mut size = (body.height() * 0.17).min(w * 0.2).clamp(26.0, 150.0);
        let g = loop {
            let font = theme::bold(size);
            let word = ui
                .painter()
                .layout_no_wrap(longest.to_owned(), font.clone(), p.text)
                .size()
                .x;
            let g = ui.painter().layout(title.clone(), font, p.text, w);
            if size <= 24.0 || (g.rows.len() <= 3 && word <= w) {
                break g;
            }
            size *= 0.92;
        };
        let extra = (!extra.is_empty()).then(|| {
            let font = theme::bold((size * 0.4).clamp(18.0, 44.0));
            one_line(ui, extra, font, p.text, w)
        });
        let extra_h = extra.as_ref().map_or(0.0, |g| g.size().y + 4.0);
        let artist = one_line(
            ui,
            t.artist(),
            theme::regular((size * 0.36).clamp(17.0, 38.0)),
            p.secondary,
            w,
        );
        // söylenen satır için altta yer
        let line_size = (body.height() * 0.036).clamp(18.0, 34.0);
        let foot = body.bottom() - line_size * 3.4;
        let high = foot - g.size().y - extra_h - artist.size().y - 12.0;
        let y = if wide {
            high.max(body.top())
        } else {
            high.max(body.top() + body.height() * 0.4)
        };
        let below = y + g.size().y + extra_h + 6.0;
        if let Some(e) = extra {
            ui.painter().galley(pos2(left, y + g.size().y), e, p.text);
        }
        ui.painter().galley(pos2(left - size * 0.04, y), g, p.text);
        ui.painter()
            .galley(pos2(left, below), artist.clone(), p.secondary);

        if let LyrState::Ready(s) = &self.lyr.state {
            if let Some(l) = s.lyrics.as_ref().filter(|l| l.synced && !l.instrumental) {
                let ms = s.lyric_ms(self.pos_ms());
                if let Some(x) = lyrics::current_line(&l.lines, ms).and_then(|i| l.lines.get(i)) {
                    // satır değişince belirir
                    let k = ((ms - x.ms as i64) as f32 / 260.0).clamp(0.0, 1.0);
                    let c = theme::fade(p.text, 0.92 * k);
                    let font = theme::regular(line_size);
                    let g = ui.painter().layout(x.text.clone(), font, c, w);
                    let at = pos2(left, below + artist.size().y + line_size * 0.7 + (1.0 - k) * 6.0);
                    ui.painter().galley(at, g, c);
                }
            }
        }
        // düğmeler yokken nerede olduğumuzu ince bir çizgi söyler
        let dur = t.duration_ms().max(1) as f32;
        let f = (self.pos_ms() as f32 / dur).clamp(0.0, 1.0);
        if a < 0.99 {
            let line = Rect::from_min_max(pos2(screen.left(), screen.bottom() - 3.0), screen.max);
            let c = theme::fade(p.accent, 1.0 - a);
            ui.painter()
                .rect_filled(Rect::from_min_size(line.min, vec2(line.width() * f, 3.0)), 0.0, c);
        }
        if self.is_playing() {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }

    // ---------- yalnızca sözler

    pub(super) fn lyrics_look(&mut self, ui: &mut egui::Ui, body: Rect, t: &Track, a: f32) {
        self.ensure_lyrics();
        let head = Rect::from_min_size(body.min, vec2(body.width(), 66.0));
        self.karaoke_title(ui, head, t, a);
        let w = (body.width() - 80.0).min(960.0);
        let area = Rect::from_center_size(
            pos2(body.center().x, (head.bottom() + body.bottom()) / 2.0),
            vec2(w, body.bottom() - head.bottom()),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area)
                .layout(Layout::top_down(Align::Min)),
        );
        self.lyrics_view(&mut child, t);
    }

    /// Söz yazısının boyu: yalnızca sözler görünümünde daha büyük
    pub(super) fn lyrics_zoom(&self) -> f32 {
        let alone = self.now.open && self.now.look == NowLook::Lyrics && self.karaoke.is_none();
        if alone && !self.mini {
            1.35
        } else {
            1.0
        }
    }

    pub(super) fn now_empty(&self, ui: &egui::Ui, body: Rect) {
        ui.painter().text(
            body.center(),
            Align2::CENTER_CENTER,
            t!(
                "Bir parça çal; kapağı ve sözleri burada görünsün",
                "Play something to see its cover and lyrics here"
            ),
            theme::regular(17.0),
            theme::p().secondary,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_the_record() {
        assert!((turn_of(0.1, 0.4) - 0.3).abs() < 1e-5);
        assert!((turn_of(0.1, TAU - 0.1) + 0.2).abs() < 1e-5);
        assert!((turn_of(3.0, -3.0) - 0.2832).abs() < 1e-3);
        // yavaş çevirince gerçek plak: bir tur 1,8 sn; hızlı çevirince çok daha uzağa, ama sınırlı
        assert!((wound(1.0, 0.1) - 1.8).abs() < 0.1);
        assert!(wound(1.0, 2.0) > 20.0 && wound(1.0, 9.0) < 30.0);
        assert!(wound(-0.5, 0.0) < -0.89);
    }
}
