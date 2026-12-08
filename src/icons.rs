//! Rust, icons.rs, painter ile çizilen ikonlar — font glyph'ine bağımlı değil

use crate::app::{BAR_BG, ORANGE, TEXT};
use eframe::egui::{
    pos2, vec2, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, Ui,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    RepeatOne,
    Volume,
    Mute,
    Heart,
    Moon,
    Mini,
    Expand,
}

pub fn button(ui: &mut Ui, icon: Icon, size: f32, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if resp.hovered() {
        ui.painter()
            .circle_filled(rect.center(), size * 0.5, Color32::from_white_alpha(14));
    }
    let color = if active {
        ORANGE
    } else if resp.hovered() {
        Color32::WHITE
    } else {
        TEXT
    };
    paint(ui.painter(), icon, rect.shrink(size * 0.27), color);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Turuncu daire içinde büyük oynat/duraklat (parça sayfası stili).
pub fn big_play(ui: &mut Ui, playing: bool) -> Response {
    let size = 56.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let fill = if resp.hovered() {
        Color32::from_rgb(255, 115, 45)
    } else {
        ORANGE
    };
    ui.painter().circle_filled(rect.center(), size / 2.0, fill);
    let nudge = if playing { 0.0 } else { 2.0 };
    let inner = Rect::from_center_size(rect.center() + vec2(nudge, 0.0), vec2(18.0, 22.0));
    let icon = if playing { Icon::Pause } else { Icon::Play };
    paint(ui.painter(), icon, inner, Color32::WHITE);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn logo(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
    for (i, h) in [0.35, 0.7, 1.0, 0.55, 0.85, 0.4].iter().enumerate() {
        let x = rect.left() + i as f32 * 4.6;
        let top = rect.bottom() - rect.height() * h;
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(x, top), pos2(x + 3.0, rect.bottom())),
            1.0,
            ORANGE,
        );
    }
    ui.label(RichText::new("RustCloud").size(20.0).strong().color(ORANGE));
}

fn tri(p: &Painter, pts: [Pos2; 3], c: Color32) {
    // saat yönünde (ekran koordinatı, y aşağı)
    p.add(Shape::convex_polygon(pts.to_vec(), c, Stroke::NONE));
}

fn arc(p: &Painter, center: Pos2, radius: f32, stroke: Stroke) {
    let pts: Vec<Pos2> = (0..=8)
        .map(|k| {
            let a = (-50.0 + k as f32 * 12.5).to_radians();
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    p.add(Shape::line(pts, stroke));
}

pub fn paint(p: &Painter, icon: Icon, r: Rect, c: Color32) {
    let (w, h) = (r.width(), r.height());
    let cy = r.center().y;
    let stroke = Stroke::new((w * 0.11).max(1.5), c);
    match icon {
        Icon::Play => tri(p, [r.left_top(), pos2(r.right(), cy), r.left_bottom()], c),
        Icon::Pause => {
            let bw = w * 0.32;
            p.rect_filled(
                Rect::from_min_size(pos2(r.left() + w * 0.06, r.top()), vec2(bw, h)),
                1.0,
                c,
            );
            p.rect_filled(
                Rect::from_min_size(pos2(r.right() - w * 0.06 - bw, r.top()), vec2(bw, h)),
                1.0,
                c,
            );
        }
        Icon::Next => {
            let bar = w * 0.16;
            tri(
                p,
                [
                    r.left_top(),
                    pos2(r.right() - bar - w * 0.04, cy),
                    r.left_bottom(),
                ],
                c,
            );
            p.rect_filled(
                Rect::from_min_size(pos2(r.right() - bar, r.top()), vec2(bar, h)),
                0.0,
                c,
            );
        }
        Icon::Prev => {
            let bar = w * 0.16;
            p.rect_filled(Rect::from_min_size(r.left_top(), vec2(bar, h)), 0.0, c);
            tri(
                p,
                [
                    r.right_top(),
                    r.right_bottom(),
                    pos2(r.left() + bar + w * 0.04, cy),
                ],
                c,
            );
        }
        Icon::Shuffle => {
            let a = w * 0.3;
            p.line_segment([r.left_bottom(), r.right_top()], stroke);
            p.line_segment([r.left_top(), r.right_bottom()], stroke);
            p.line_segment([r.right_top(), r.right_top() - vec2(a, 0.0)], stroke);
            p.line_segment([r.right_top(), r.right_top() + vec2(0.0, a)], stroke);
            p.line_segment([r.right_bottom(), r.right_bottom() - vec2(a, 0.0)], stroke);
            p.line_segment([r.right_bottom(), r.right_bottom() - vec2(0.0, a)], stroke);
        }
        Icon::Repeat | Icon::RepeatOne => {
            let body = r.shrink2(vec2(0.0, h * 0.2));
            p.rect_stroke(body, h * 0.22, stroke);
            let tip = pos2(body.center().x + w * 0.12, body.top());
            tri(
                p,
                [
                    tip + vec2(-w * 0.18, -h * 0.16),
                    tip + vec2(w * 0.06, 0.0),
                    tip + vec2(-w * 0.18, h * 0.16),
                ],
                c,
            );
            if icon == Icon::RepeatOne {
                p.text(
                    body.center(),
                    Align2::CENTER_CENTER,
                    "1",
                    FontId::proportional(h * 0.5),
                    c,
                );
            }
        }
        Icon::Moon => {
            // hilal: dolu daire, üstüne arka plan renginde kaydırılmış daire
            let c0 = r.center();
            let rad = w * 0.45;
            p.circle_filled(c0, rad, c);
            p.circle_filled(c0 + vec2(rad * 0.55, -rad * 0.35), rad * 0.85, BAR_BG);
        }
        Icon::Mini => {
            p.rect_stroke(r, 2.0, stroke);
            let small = Rect::from_min_max(
                pos2(r.center().x, r.center().y),
                r.right_bottom() - vec2(w * 0.12, h * 0.12),
            );
            p.rect_filled(small, 1.0, c);
        }
        Icon::Expand => {
            let a = w * 0.35;
            p.line_segment([r.left_top(), r.left_top() + vec2(a, 0.0)], stroke);
            p.line_segment([r.left_top(), r.left_top() + vec2(0.0, a)], stroke);
            p.line_segment([r.right_bottom(), r.right_bottom() - vec2(a, 0.0)], stroke);
            p.line_segment([r.right_bottom(), r.right_bottom() - vec2(0.0, a)], stroke);
            p.line_segment([r.left_top(), r.left_top() + vec2(w * 0.4, h * 0.4)], stroke);
            p.line_segment(
                [r.right_bottom(), r.right_bottom() - vec2(w * 0.4, h * 0.4)],
                stroke,
            );
        }
        Icon::Heart => {
            let rad = w * 0.26;
            p.circle_filled(pos2(r.left() + w * 0.29, r.top() + h * 0.36), rad, c);
            p.circle_filled(pos2(r.right() - w * 0.29, r.top() + h * 0.36), rad, c);
            tri(
                p,
                [
                    pos2(r.left() + w * 0.04, r.top() + h * 0.44),
                    pos2(r.right() - w * 0.04, r.top() + h * 0.44),
                    pos2(r.center().x, r.bottom() - h * 0.04),
                ],
                c,
            );
        }
        Icon::Volume | Icon::Mute => {
            let cone = Rect::from_min_max(
                pos2(r.left(), cy - h * 0.18),
                pos2(r.left() + w * 0.22, cy + h * 0.18),
            );
            p.rect_filled(cone, 0.0, c);
            p.add(Shape::convex_polygon(
                vec![
                    cone.right_top(),
                    pos2(r.left() + w * 0.5, r.top() + h * 0.1),
                    pos2(r.left() + w * 0.5, r.bottom() - h * 0.1),
                    cone.right_bottom(),
                ],
                c,
                Stroke::NONE,
            ));
            if icon == Icon::Mute {
                let x0 = r.left() + w * 0.62;
                p.line_segment([pos2(x0, cy - h * 0.2), pos2(r.right(), cy + h * 0.2)], stroke);
                p.line_segment([pos2(x0, cy + h * 0.2), pos2(r.right(), cy - h * 0.2)], stroke);
            } else {
                let center = pos2(r.left() + w * 0.5, cy);
                arc(p, center, w * 0.24, stroke);
                arc(p, center, w * 0.46, stroke);
            }
        }
    }
}
