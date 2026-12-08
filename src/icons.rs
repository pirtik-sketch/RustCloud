//! Rust, icons.rs, painter ile çizilen ikonlar — font glyph'ine bağımlı değil, temaya göre renklenir

use crate::theme;
use eframe::egui::{
    pos2, vec2, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui,
};

#[derive(Clone, Copy, PartialEq)]
#[allow(dead_code)] // bazı ikonlar şimdilik kullanılmıyor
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
    Home,
    Search,
    Library,
    Gear,
    Back,
    Forward,
    Queue,
    Viz,
    More,
    Clock,
    Close,
    Feed,
    Person,
    Repost,
    Share,
    Comment,
    Plus,
    Chevron,
}

/// Yuvarlak, üzerine gelince parlayan ikon düğmesi
pub fn button(ui: &mut Ui, icon: Icon, size: f32, active: bool) -> Response {
    let p = theme::p();
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let color = if active {
        p.accent
    } else if resp.hovered() {
        p.text
    } else {
        p.secondary
    };
    paint(ui.painter(), icon, rect.shrink(size * 0.27), color);
    if active && matches!(icon, Icon::Shuffle | Icon::Repeat | Icon::RepeatOne) {
        ui.painter()
            .circle_filled(pos2(rect.center().x, rect.bottom() - 2.0), 2.0, p.accent);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Renkleri verilen ikon düğmesi (koyu üst çubuk gibi temadan bağımsız zeminler için)
pub fn button_colored(ui: &mut Ui, icon: Icon, size: f32, normal: Color32, hover: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let color = if resp.hovered() { hover } else { normal };
    paint(ui.painter(), icon, rect.shrink(size * 0.27), color);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Daire içinde ikon (oynatıcı çubuğundaki büyük oynat düğmesi gibi)
pub fn round_button(ui: &mut Ui, icon: Icon, size: f32, fill: Color32, fg: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let r = if resp.hovered() { size * 0.52 } else { size * 0.5 };
    ui.painter().circle_filled(rect.center(), r, fill);
    let nudge = if icon == Icon::Play { size * 0.04 } else { 0.0 };
    let inner = Rect::from_center_size(rect.center() + vec2(nudge, 0.0), vec2(size * 0.36, size * 0.4));
    paint(ui.painter(), icon, inner, fg);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn tri(p: &Painter, pts: [Pos2; 3], c: Color32) {
    // saat yönünde (ekran koordinatı, y aşağı)
    p.add(Shape::convex_polygon(pts.to_vec(), c, Stroke::NONE));
}

fn arc(p: &Painter, center: Pos2, radius: f32, from_deg: f32, to_deg: f32, stroke: Stroke) {
    let steps = 12;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|k| {
            let a = (from_deg + (to_deg - from_deg) * k as f32 / steps as f32).to_radians();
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
            let bw = w * 0.3;
            p.rect_filled(
                Rect::from_min_size(pos2(r.left() + w * 0.08, r.top()), vec2(bw, h)),
                1.0,
                c,
            );
            p.rect_filled(
                Rect::from_min_size(pos2(r.right() - w * 0.08 - bw, r.top()), vec2(bw, h)),
                1.0,
                c,
            );
        }
        Icon::Next => {
            let bar = w * 0.14;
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
                1.0,
                c,
            );
        }
        Icon::Prev => {
            let bar = w * 0.14;
            p.rect_filled(Rect::from_min_size(r.left_top(), vec2(bar, h)), 1.0, c);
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
            let a = w * 0.28;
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
                arc(p, center, w * 0.24, -50.0, 50.0, stroke);
                arc(p, center, w * 0.46, -50.0, 50.0, stroke);
            }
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
        Icon::Moon => {
            // hilal: yay ile çizilir (zemin renginden bağımsız)
            let c0 = r.center();
            let rad = w * 0.42;
            arc(p, c0, rad, 60.0, 330.0, stroke);
            arc(
                p,
                c0 + vec2(rad * 0.45, -rad * 0.3),
                rad * 0.72,
                115.0,
                285.0,
                stroke,
            );
        }
        Icon::Mini => {
            p.rect_stroke(r, 2.0, stroke);
            let small = Rect::from_min_max(r.center(), r.right_bottom() - vec2(w * 0.12, h * 0.12));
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
        Icon::Home => {
            let roof = [
                pos2(r.left(), r.top() + h * 0.45),
                pos2(r.center().x, r.top()),
                pos2(r.right(), r.top() + h * 0.45),
            ];
            p.add(Shape::line(roof.to_vec(), stroke));
            let body = Rect::from_min_max(
                pos2(r.left() + w * 0.14, r.top() + h * 0.4),
                pos2(r.right() - w * 0.14, r.bottom()),
            );
            p.add(Shape::line(
                vec![
                    body.left_top(),
                    body.left_bottom(),
                    body.right_bottom(),
                    body.right_top(),
                ],
                stroke,
            ));
            let door = Rect::from_min_max(
                pos2(r.center().x - w * 0.1, r.bottom() - h * 0.32),
                pos2(r.center().x + w * 0.1, r.bottom()),
            );
            p.rect_filled(door, 0.0, c);
        }
        Icon::Search => {
            let c0 = r.left_top() + vec2(w * 0.42, h * 0.42);
            p.circle_stroke(c0, w * 0.32, stroke);
            p.line_segment([c0 + vec2(w * 0.23, h * 0.23), r.right_bottom()], stroke);
        }
        Icon::Library => {
            for i in 0..3 {
                let x = r.left() + w * (0.08 + 0.2 * i as f32);
                p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], stroke);
            }
            p.line_segment(
                [
                    pos2(r.left() + w * 0.66, r.top() + h * 0.05),
                    pos2(r.right(), r.bottom()),
                ],
                stroke,
            );
        }
        Icon::Gear => {
            let c0 = r.center();
            for k in 0..8 {
                let a = (k as f32 * 45.0).to_radians();
                let d = vec2(a.cos(), a.sin());
                p.line_segment(
                    [c0 + d * w * 0.3, c0 + d * w * 0.5],
                    Stroke::new(stroke.width * 1.6, c),
                );
            }
            p.circle_stroke(c0, w * 0.3, stroke);
            p.circle_stroke(c0, w * 0.1, stroke);
        }
        Icon::Back | Icon::Forward => {
            let dir = if icon == Icon::Back { -1.0 } else { 1.0 };
            let c0 = r.center();
            let tip = c0 + vec2(dir * w * 0.18, 0.0);
            let tail = c0 - vec2(dir * w * 0.18, 0.0);
            p.line_segment([pos2(tail.x, r.top() + h * 0.12), tip], stroke);
            p.line_segment([tip, pos2(tail.x, r.bottom() - h * 0.12)], stroke);
        }
        Icon::Queue => {
            for i in 0..3 {
                let y = r.top() + h * (0.15 + 0.3 * i as f32);
                let x1 = if i == 2 { r.left() + w * 0.55 } else { r.right() };
                p.line_segment([pos2(r.left(), y), pos2(x1, y)], stroke);
            }
            tri(
                p,
                [
                    pos2(r.left() + w * 0.68, r.top() + h * 0.62),
                    pos2(r.right(), r.top() + h * 0.78),
                    pos2(r.left() + w * 0.68, r.bottom()),
                ],
                c,
            );
        }
        Icon::Viz => {
            for (i, hh) in [0.4, 0.8, 1.0, 0.6, 0.3].iter().enumerate() {
                let x = r.left() + w * (0.1 + 0.2 * i as f32);
                let top = cy - h * 0.5 * hh;
                let bot = cy + h * 0.5 * hh;
                p.line_segment([pos2(x, top), pos2(x, bot)], stroke);
            }
        }
        Icon::More => {
            for i in 0..3 {
                p.circle_filled(pos2(r.left() + w * (0.15 + 0.35 * i as f32), cy), w * 0.09, c);
            }
        }
        Icon::Clock => {
            let c0 = r.center();
            p.circle_stroke(c0, w * 0.46, stroke);
            p.line_segment([c0, c0 - vec2(0.0, h * 0.28)], stroke);
            p.line_segment([c0, c0 + vec2(w * 0.2, h * 0.1)], stroke);
        }
        Icon::Close => {
            p.line_segment([r.left_top(), r.right_bottom()], stroke);
            p.line_segment([r.right_top(), r.left_bottom()], stroke);
        }
        Icon::Person => {
            p.circle_stroke(pos2(r.center().x, r.top() + h * 0.28), w * 0.22, stroke);
            arc(
                p,
                pos2(r.center().x, r.bottom() + h * 0.05),
                w * 0.45,
                200.0,
                340.0,
                stroke,
            );
        }
        Icon::Repost => {
            let top = r.top() + h * 0.28;
            let bot = r.bottom() - h * 0.28;
            p.add(Shape::line(
                vec![
                    pos2(r.left() + w * 0.1, bot),
                    pos2(r.left() + w * 0.1, top),
                    pos2(r.right() - w * 0.15, top),
                ],
                stroke,
            ));
            tri(
                p,
                [
                    pos2(r.right() - w * 0.2, top - h * 0.16),
                    pos2(r.right(), top),
                    pos2(r.right() - w * 0.2, top + h * 0.16),
                ],
                c,
            );
            p.add(Shape::line(
                vec![
                    pos2(r.right() - w * 0.1, top),
                    pos2(r.right() - w * 0.1, bot),
                    pos2(r.left() + w * 0.15, bot),
                ],
                stroke,
            ));
            tri(
                p,
                [
                    pos2(r.left() + w * 0.2, bot + h * 0.16),
                    pos2(r.left(), bot),
                    pos2(r.left() + w * 0.2, bot - h * 0.16),
                ],
                c,
            );
        }
        Icon::Share => {
            let body = Rect::from_min_max(
                pos2(r.left() + w * 0.1, r.top() + h * 0.4),
                r.right_bottom() - vec2(w * 0.1, 0.0),
            );
            p.add(Shape::line(
                vec![
                    pos2(body.left() + w * 0.2, body.top()),
                    body.left_top(),
                    body.left_bottom(),
                    body.right_bottom(),
                    body.right_top(),
                    pos2(body.right() - w * 0.2, body.top()),
                ],
                stroke,
            ));
            p.line_segment(
                [
                    pos2(r.center().x, r.top()),
                    pos2(r.center().x, r.bottom() - h * 0.3),
                ],
                stroke,
            );
            p.line_segment(
                [
                    pos2(r.center().x, r.top()),
                    pos2(r.center().x - w * 0.2, r.top() + h * 0.2),
                ],
                stroke,
            );
            p.line_segment(
                [
                    pos2(r.center().x, r.top()),
                    pos2(r.center().x + w * 0.2, r.top() + h * 0.2),
                ],
                stroke,
            );
        }
        Icon::Comment => {
            let body = Rect::from_min_max(r.left_top(), pos2(r.right(), r.bottom() - h * 0.25));
            p.rect_stroke(body, 2.0, stroke);
            tri(
                p,
                [
                    pos2(r.left() + w * 0.2, body.bottom()),
                    pos2(r.left() + w * 0.45, body.bottom()),
                    pos2(r.left() + w * 0.2, r.bottom()),
                ],
                c,
            );
        }
        Icon::Plus => {
            p.line_segment(
                [pos2(r.center().x, r.top()), pos2(r.center().x, r.bottom())],
                stroke,
            );
            p.line_segment([pos2(r.left(), cy), pos2(r.right(), cy)], stroke);
        }
        Icon::Chevron => {
            p.add(Shape::line(
                vec![
                    pos2(r.left(), r.top() + h * 0.3),
                    pos2(r.center().x, r.bottom() - h * 0.3),
                    pos2(r.right(), r.top() + h * 0.3),
                ],
                stroke,
            ));
        }
        Icon::Feed => {
            let c0 = r.left_bottom() + vec2(w * 0.12, -h * 0.12);
            p.circle_filled(c0, w * 0.1, c);
            arc(p, c0, w * 0.45, -90.0, 0.0, stroke);
            arc(p, c0, w * 0.8, -90.0, 0.0, stroke);
        }
    }
}
