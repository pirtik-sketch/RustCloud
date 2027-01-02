//! Rust, icons.rs, painter ile çizilen ikonlar — font glyph'ine bağımlı değil, temaya göre renklenir

use crate::theme;
use eframe::egui::{
    pos2, vec2, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui,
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
    Check,
    /// ekolayzer: üç dikey sürgü
    Sliders,
    /// tırnak işareti: şarkı sözleri
    Lyrics,
    HeartLine,
    Download,
    Refresh,
    Radio,
    Sparkle,
    People,
    Trash,
    Pencil,
    Fullscreen,
    Drag,
    Import,
    Keyboard,
    Palette,
    Speaker,
    Link,
    Bolt,
    Info,
    /// mikrofon: karaoke
    Mic,
    /// köşe hapı
    Pill,
    /// pikap: otomatik DJ
    Dj,
    Drop,
    Flame,
    Wind,
    Wave,
    Folder,
    /// çalar saat
    Alarm,
    Headphones,
    /// yer imi: şarkıya özel ses
    Pin,
    /// soru işareti: şarkı bilmece
    Quiz,
    Phone,
    Undo,
    /// rozetler
    Trophy,
    /// anılar
    Calendar,
    Sort,
    Copy,
    /// bu çalan ne: büyüteç içinde ses
    Hear,
    Picture,
    Sun,
    /// kenar çubuğunu aç/kapa
    Menu,
    Up,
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

fn arc_points(center: Pos2, radius: f32, from_deg: f32, to_deg: f32) -> impl Iterator<Item = Pos2> {
    let steps = 12;
    (0..=steps).map(move |k| {
        let a = (from_deg + (to_deg - from_deg) * k as f32 / steps as f32).to_radians();
        center + vec2(a.cos(), a.sin()) * radius
    })
}

fn arc(p: &Painter, center: Pos2, radius: f32, from_deg: f32, to_deg: f32, stroke: Stroke) {
    p.add(Shape::line(
        arc_points(center, radius, from_deg, to_deg).collect(),
        stroke,
    ));
}

/// Verilen noktalardan geçen yumuşak kapalı eğri (0..1 kutusunda)
fn blob(p: &Painter, r: Rect, pts: &[(f32, f32)], stroke: Stroke) {
    let n = pts.len();
    let at = |i: usize| pos2(pts[i % n].0, pts[i % n].1).to_vec2();
    let mut out = Vec::with_capacity(n * 5);
    for i in 0..n {
        let (a, b, c, d) = (at(i + n - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..5 {
            // Catmull-Rom
            let t = k as f32 / 5.0;
            let q = b
                + ((c - a) * t
                    + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t
                    + (b * 3.0 - a - c * 3.0 + d) * t * t * t)
                    * 0.5;
            out.push(r.min + q * r.size());
        }
    }
    p.add(Shape::closed_line(out, stroke));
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
            // hilal: dış daire ile onu kesen ikinci dairenin yayları uç uca (zemin renginden bağımsız)
            let rad = w * 0.46;
            let c0 = r.center();
            let cut = c0 + vec2(rad * 0.55, -rad * 0.45);
            let mut pts: Vec<Pos2> = arc_points(c0, rad, 14.8, 266.6).collect();
            pts.extend(arc_points(cut, rad * 0.82, 222.0, 59.4));
            p.add(Shape::closed_line(pts, stroke));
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
        Icon::Menu => {
            for k in [0.2f32, 0.5, 0.8] {
                let y = r.top() + h * k;
                p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], stroke);
            }
        }
        Icon::Up => {
            p.add(Shape::line(
                vec![
                    pos2(r.left(), r.bottom() - h * 0.3),
                    pos2(r.center().x, r.top() + h * 0.3),
                    pos2(r.right(), r.bottom() - h * 0.3),
                ],
                stroke,
            ));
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
        Icon::Check => {
            p.add(Shape::line(
                vec![
                    pos2(r.left() + w * 0.06, r.top() + h * 0.54),
                    pos2(r.left() + w * 0.38, r.bottom() - h * 0.16),
                    pos2(r.right() - w * 0.04, r.top() + h * 0.18),
                ],
                Stroke::new(stroke.width * 1.2, c),
            ));
        }
        Icon::Sliders => {
            for (k, knob) in [0.32f32, 0.68, 0.42].iter().enumerate() {
                let x = r.left() + w * (0.14 + 0.36 * k as f32);
                let y = r.top() + h * knob;
                p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], stroke);
                p.circle_filled(pos2(x, y), w * 0.15, c);
            }
        }
        Icon::Lyrics => {
            // iki tırnak: dolu nokta + kuyruk
            for k in 0..2 {
                let x = r.left() + w * (0.24 + 0.5 * k as f32);
                let y = r.top() + h * 0.56;
                p.circle_filled(pos2(x, y), w * 0.17, c);
                p.add(Shape::line(
                    vec![
                        pos2(x - w * 0.13, y),
                        pos2(x - w * 0.12, r.top() + h * 0.36),
                        pos2(x + w * 0.1, r.top() + h * 0.16),
                    ],
                    stroke,
                ));
            }
        }
        Icon::Mic => {
            let body = Rect::from_min_max(
                pos2(r.center().x - w * 0.19, r.top()),
                pos2(r.center().x + w * 0.19, r.top() + h * 0.62),
            );
            p.rect_filled(body, w * 0.19, c);
            let (cx, cy) = (r.center().x, r.top() + h * 0.42);
            let arc = (0..=12)
                .map(|k| {
                    let a = std::f32::consts::PI * k as f32 / 12.0;
                    pos2(cx + a.cos() * w * 0.36, cy + a.sin() * h * 0.37)
                })
                .collect();
            p.add(Shape::line(arc, stroke));
            p.line_segment([pos2(cx, cy + h * 0.37), pos2(cx, r.bottom())], stroke);
            p.line_segment(
                [pos2(cx - w * 0.2, r.bottom()), pos2(cx + w * 0.2, r.bottom())],
                stroke,
            );
        }
        Icon::Pill => {
            let body = Rect::from_center_size(r.center(), vec2(w * 1.1, h * 0.52));
            p.rect_stroke(body, h * 0.26, stroke);
            p.circle_filled(pos2(body.left() + h * 0.27, body.center().y), h * 0.12, c);
        }
        Icon::HeartLine => {
            let mut pts = Vec::with_capacity(40);
            for k in 0..=36 {
                // klasik kalp eğrisi, birim kareye oturtulmuş
                let t = k as f32 / 36.0 * std::f32::consts::TAU;
                let x = 16.0 * t.sin().powi(3);
                let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
                pts.push(pos2(
                    r.center().x + x / 34.0 * w,
                    r.center().y - (y + 2.5) / 31.0 * h,
                ));
            }
            p.add(Shape::line(pts, stroke));
        }
        Icon::Download | Icon::Import => {
            let x = r.center().x;
            let (top, tip) = if icon == Icon::Download {
                (r.top(), r.top() + h * 0.66)
            } else {
                (r.top() + h * 0.66, r.top())
            };
            let d = if icon == Icon::Download { -1.0 } else { 1.0 };
            p.line_segment([pos2(x, top), pos2(x, tip)], stroke);
            p.add(Shape::line(
                vec![
                    pos2(x - w * 0.24, tip + d * h * 0.24),
                    pos2(x, tip),
                    pos2(x + w * 0.24, tip + d * h * 0.24),
                ],
                stroke,
            ));
            p.add(Shape::line(
                vec![
                    pos2(r.left() + w * 0.04, r.top() + h * 0.7),
                    pos2(r.left() + w * 0.04, r.bottom()),
                    pos2(r.right() - w * 0.04, r.bottom()),
                    pos2(r.right() - w * 0.04, r.top() + h * 0.7),
                ],
                stroke,
            ));
        }
        Icon::Refresh => {
            let c0 = r.center();
            arc(p, c0, w * 0.4, -30.0, 270.0, stroke);
            let tip = c0 + vec2(0.0, -h * 0.4);
            tri(
                p,
                [
                    tip + vec2(-w * 0.02, -h * 0.2),
                    tip + vec2(w * 0.26, 0.0),
                    tip + vec2(-w * 0.02, h * 0.2),
                ],
                c,
            );
        }
        Icon::Radio => {
            let c0 = r.center();
            p.circle_filled(c0, w * 0.11, c);
            for rad in [0.28f32, 0.48] {
                arc(p, c0, w * rad, -48.0, 48.0, stroke);
                arc(p, c0, w * rad, 132.0, 228.0, stroke);
            }
        }
        Icon::Sparkle => {
            let star = |c0: Pos2, s: f32| {
                let k = 0.24;
                for q in 0..4 {
                    let a = (q as f32 * 90.0).to_radians();
                    let dir = vec2(a.cos(), a.sin());
                    let side = vec2(-dir.y, dir.x);
                    tri(p, [c0 - side * s * k, c0 + dir * s, c0 + side * s * k], c);
                }
                p.circle_filled(c0, s * k, c);
            };
            star(pos2(r.left() + w * 0.4, r.top() + h * 0.56), w * 0.4);
            star(pos2(r.left() + w * 0.82, r.top() + h * 0.2), w * 0.19);
        }
        Icon::People => {
            for (x, s) in [(0.36f32, 1.0f32), (0.76, 0.8)] {
                let cx = r.left() + w * x;
                p.circle_stroke(pos2(cx, r.top() + h * 0.3), w * 0.16 * s, stroke);
                arc(
                    p,
                    pos2(cx, r.bottom() + h * 0.02),
                    w * 0.34 * s,
                    200.0,
                    if s < 1.0 { 345.0 } else { 340.0 },
                    stroke,
                );
            }
        }
        Icon::Trash => {
            p.line_segment(
                [
                    pos2(r.left() + w * 0.06, r.top() + h * 0.2),
                    pos2(r.right() - w * 0.06, r.top() + h * 0.2),
                ],
                stroke,
            );
            p.line_segment(
                [
                    pos2(r.center().x - w * 0.14, r.top() + h * 0.04),
                    pos2(r.center().x + w * 0.14, r.top() + h * 0.04),
                ],
                stroke,
            );
            p.add(Shape::line(
                vec![
                    pos2(r.left() + w * 0.18, r.top() + h * 0.24),
                    pos2(r.left() + w * 0.24, r.bottom()),
                    pos2(r.right() - w * 0.24, r.bottom()),
                    pos2(r.right() - w * 0.18, r.top() + h * 0.24),
                ],
                stroke,
            ));
        }
        Icon::Pencil => {
            let (a, b) = (
                pos2(r.left() + w * 0.12, r.bottom() - h * 0.12),
                pos2(r.right() - w * 0.1, r.top() + h * 0.1),
            );
            p.line_segment(
                [a + vec2(w * 0.12, -h * 0.12), b],
                Stroke::new(stroke.width * 2.2, c),
            );
            tri(
                p,
                [a, a + vec2(w * 0.06, -h * 0.22), a + vec2(w * 0.22, -h * 0.06)],
                c,
            );
        }
        Icon::Fullscreen => {
            let a = w * 0.3;
            for (corner, dx, dy) in [
                (r.left_top(), 1.0, 1.0),
                (r.right_top(), -1.0, 1.0),
                (r.left_bottom(), 1.0, -1.0),
                (r.right_bottom(), -1.0, -1.0),
            ] {
                p.add(Shape::line(
                    vec![corner + vec2(a * dx, 0.0), corner, corner + vec2(0.0, a * dy)],
                    stroke,
                ));
            }
        }
        Icon::Drag => {
            for i in 0..3 {
                for j in 0..2 {
                    p.circle_filled(
                        pos2(
                            r.left() + w * (0.32 + 0.36 * j as f32),
                            r.top() + h * (0.18 + 0.32 * i as f32),
                        ),
                        w * 0.08,
                        c,
                    );
                }
            }
        }
        Icon::Keyboard => {
            let body = r.shrink2(vec2(0.0, h * 0.18));
            p.rect_stroke(body, 2.0, stroke);
            for i in 0..3 {
                p.circle_filled(
                    pos2(r.left() + w * (0.26 + 0.24 * i as f32), cy - h * 0.08),
                    w * 0.05,
                    c,
                );
            }
            p.line_segment(
                [
                    pos2(r.left() + w * 0.3, cy + h * 0.14),
                    pos2(r.right() - w * 0.3, cy + h * 0.14),
                ],
                stroke,
            );
        }
        Icon::Palette => {
            let c0 = r.center();
            p.circle_stroke(c0, w * 0.45, stroke);
            for k in 0..4 {
                let a = (200.0 + k as f32 * 50.0f32).to_radians();
                p.circle_filled(c0 + vec2(a.cos(), a.sin()) * w * 0.24, w * 0.07, c);
            }
        }
        Icon::Speaker => {
            p.rect_stroke(r.shrink2(vec2(w * 0.16, 0.0)), 2.0, stroke);
            p.circle_stroke(pos2(r.center().x, r.top() + h * 0.64), w * 0.17, stroke);
            p.circle_filled(pos2(r.center().x, r.top() + h * 0.24), w * 0.08, c);
        }
        Icon::Link => {
            let d = vec2(w * 0.2, -h * 0.2);
            for s in [-1.0f32, 1.0] {
                let c0 = r.center() + d * s * 0.8;
                let from = if s < 0.0 { 20.0 } else { 200.0 };
                arc(p, c0, w * 0.24, from, from + 230.0, stroke);
            }
            p.line_segment([r.center() - d * 0.7, r.center() + d * 0.7], stroke);
        }
        Icon::Bolt => {
            tri(
                p,
                [
                    pos2(r.left() + w * 0.62, r.top()),
                    pos2(r.left() + w * 0.62, r.top() + h * 0.56),
                    pos2(r.left() + w * 0.16, r.top() + h * 0.56),
                ],
                c,
            );
            tri(
                p,
                [
                    pos2(r.left() + w * 0.38, r.top() + h * 0.44),
                    pos2(r.left() + w * 0.84, r.top() + h * 0.44),
                    pos2(r.left() + w * 0.38, r.bottom()),
                ],
                c,
            );
        }
        Icon::Dj => {
            // plak, ortasındaki göbek ve iğne kolu
            let c0 = pos2(r.left() + w * 0.42, r.top() + h * 0.56);
            p.circle_stroke(c0, w * 0.38, stroke);
            p.circle_filled(c0, w * 0.1, c);
            let hub = pos2(r.right() - w * 0.08, r.top() + h * 0.1);
            let knee = pos2(hub.x, r.top() + h * 0.56);
            p.circle_filled(hub, w * 0.075, c);
            p.line_segment([hub, knee], stroke);
            p.line_segment([knee, c0 + vec2(w * 0.24, h * 0.2)], stroke);
        }
        Icon::Alarm => {
            let c0 = pos2(r.center().x, r.top() + h * 0.55);
            p.circle_stroke(c0, w * 0.37, stroke);
            p.line_segment([c0, c0 - vec2(0.0, h * 0.2)], stroke);
            p.line_segment([c0, c0 + vec2(w * 0.14, h * 0.08)], stroke);
            for s in [-1.0, 1.0] {
                // zil kulakları ve ayaklar
                p.line_segment(
                    [
                        pos2(r.center().x + s * w * 0.26, r.top() + h * 0.03),
                        pos2(r.center().x + s * w * 0.46, r.top() + h * 0.2),
                    ],
                    stroke,
                );
                p.line_segment(
                    [
                        c0 + vec2(s * w * 0.26, h * 0.27),
                        c0 + vec2(s * w * 0.36, h * 0.42),
                    ],
                    stroke,
                );
            }
        }
        Icon::Phone => {
            let b = Rect::from_center_size(r.center(), vec2(w * 0.62, h));
            p.rect_stroke(b, w * 0.14, stroke);
            let y = b.bottom() - h * 0.17;
            p.line_segment(
                [pos2(b.center().x - w * 0.09, y), pos2(b.center().x + w * 0.09, y)],
                stroke,
            );
        }
        Icon::Quiz => {
            arc(
                p,
                pos2(r.center().x, r.top() + h * 0.27),
                w * 0.25,
                180.0,
                405.0,
                stroke,
            );
            let x = r.center().x;
            let bend = pos2(x + w * 0.177, r.top() + h * 0.447);
            p.line_segment([bend, pos2(x, r.top() + h * 0.58)], stroke);
            p.line_segment([pos2(x, r.top() + h * 0.58), pos2(x, r.top() + h * 0.7)], stroke);
            p.circle_filled(pos2(x, r.top() + h * 0.93), stroke.width * 0.8, c);
        }
        Icon::Undo => {
            let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
            let mut line = vec![at(0.06, 0.36)];
            line.extend(arc_points(at(0.64, 0.61), w * 0.25, -90.0, 90.0));
            line.push(at(0.3, 0.86));
            p.add(Shape::line(line, stroke));
            let head = vec![at(0.3, 0.1), at(0.05, 0.36), at(0.3, 0.62)];
            p.add(Shape::line(head, stroke));
        }
        Icon::Trophy => {
            let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
            let cup = [
                (0.24, 0.06),
                (0.76, 0.06),
                (0.73, 0.42),
                (0.5, 0.62),
                (0.27, 0.42),
            ];
            let cup = cup.iter().map(|q| at(q.0, q.1)).collect();
            p.add(Shape::closed_line(cup, stroke));
            arc(p, at(0.22, 0.24), w * 0.15, 95.0, 265.0, stroke);
            arc(p, at(0.78, 0.24), w * 0.15, -85.0, 85.0, stroke);
            p.line_segment([at(0.5, 0.62), at(0.5, 0.9)], stroke);
            p.line_segment([at(0.28, 0.94), at(0.72, 0.94)], stroke);
        }
        Icon::Calendar => {
            let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
            p.rect_stroke(
                Rect::from_min_max(at(0.06, 0.16), at(0.94, 0.94)),
                w * 0.12,
                stroke,
            );
            p.line_segment([at(0.06, 0.42), at(0.94, 0.42)], stroke);
            for x in [0.3, 0.7] {
                p.line_segment([at(x, 0.02), at(x, 0.24)], stroke);
            }
            p.circle_filled(at(0.66, 0.68), w * 0.09, c);
        }
        Icon::Sort => {
            for (k, len) in [0.96, 0.66, 0.36].into_iter().enumerate() {
                let y = r.top() + h * (0.18 + 0.32 * k as f32);
                p.line_segment([pos2(r.left(), y), pos2(r.left() + w * len, y)], stroke);
            }
        }
        Icon::Copy => {
            let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
            let back = [(0.3, 0.68), (0.06, 0.68), (0.06, 0.06), (0.68, 0.06), (0.68, 0.3)];
            p.add(Shape::line(back.iter().map(|q| at(q.0, q.1)).collect(), stroke));
            p.rect_stroke(
                Rect::from_min_max(at(0.32, 0.32), at(0.94, 0.94)),
                w * 0.06,
                stroke,
            );
        }
        Icon::Hear => {
            let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
            p.circle_stroke(at(0.42, 0.42), w * 0.37, stroke);
            p.line_segment([at(0.7, 0.7), at(0.97, 0.97)], stroke);
            let thin = Stroke::new(stroke.width * 0.9, c);
            for (x, l) in [(0.28, 0.1), (0.42, 0.19), (0.56, 0.1)] {
                p.line_segment([at(x, 0.42 - l), at(x, 0.42 + l)], thin);
            }
        }
        Icon::Sun => {
            let c0 = r.center();
            p.circle_filled(c0, w * 0.2, c);
            for k in 0..8 {
                let d = eframe::egui::Vec2::angled(k as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c0 + d * w * 0.34, c0 + d * w * 0.48], stroke);
            }
        }
        Icon::Picture => {
            let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
            p.rect_stroke(Rect::from_min_max(at(0.03, 0.1), at(0.97, 0.9)), w * 0.1, stroke);
            p.circle_filled(at(0.3, 0.36), w * 0.09, c);
            let hill = [(0.08, 0.84), (0.4, 0.52), (0.58, 0.68), (0.74, 0.5), (0.94, 0.74)];
            p.add(Shape::line(hill.iter().map(|q| at(q.0, q.1)).collect(), stroke));
        }
        Icon::Pin => {
            let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
            let line = [(0.14, 0.02), (0.86, 0.02), (0.86, 0.98), (0.5, 0.7), (0.14, 0.98)];
            let pts = line.iter().map(|q| at(q.0, q.1)).collect();
            p.add(Shape::closed_line(pts, stroke));
        }
        Icon::Headphones => {
            let c0 = pos2(r.center().x, r.top() + h * 0.5);
            arc(p, c0, w * 0.44, 180.0, 360.0, stroke);
            for s in [-1.0f32, 1.0] {
                let x = c0.x + s * w * 0.44;
                p.line_segment([pos2(x, c0.y), pos2(x, r.top() + h * 0.74)], stroke);
                let cup = Rect::from_center_size(
                    pos2(x - s * w * 0.09, r.top() + h * 0.74),
                    vec2(w * 0.2, h * 0.4),
                );
                p.rect_filled(cup, w * 0.07, c);
            }
        }
        Icon::Folder => {
            let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
            let line = [
                (0.02, 0.86),
                (0.02, 0.16),
                (0.36, 0.16),
                (0.47, 0.30),
                (0.98, 0.30),
                (0.98, 0.86),
            ];
            let pts = line.iter().map(|q| at(q.0, q.1)).collect();
            p.add(Shape::closed_line(pts, stroke));
        }
        Icon::Drop => {
            // sivri tepe, yuvarlak dip
            let c0 = pos2(r.center().x, r.top() + h * 0.63);
            let mut pts = vec![pos2(c0.x, r.top())];
            pts.extend(arc_points(c0, w * 0.35, -28.0, 208.0));
            p.add(Shape::closed_line(pts, stroke));
            arc(p, c0, w * 0.18, 30.0, 95.0, stroke);
        }
        Icon::Flame => {
            let out = [
                (0.54, 0.0),
                (0.62, 0.22),
                (0.80, 0.42),
                (0.86, 0.68),
                (0.70, 0.93),
                (0.48, 1.0),
                (0.25, 0.93),
                (0.13, 0.68),
                (0.22, 0.44),
                (0.35, 0.52),
                (0.40, 0.25),
            ];
            blob(p, r, &out, stroke);
        }
        Icon::Wind => {
            // iki esinti, uçları kıvrık
            let y = |k: f32| r.top() + h * k;
            let x = |k: f32| r.left() + w * k;
            p.line_segment([pos2(x(0.0), y(0.40)), pos2(x(0.62), y(0.40))], stroke);
            arc(p, pos2(x(0.62), y(0.24)), h * 0.16, 90.0, -150.0, stroke);
            p.line_segment([pos2(x(0.14), y(0.62)), pos2(x(0.78), y(0.62))], stroke);
            arc(p, pos2(x(0.78), y(0.79)), h * 0.17, -90.0, 150.0, stroke);
        }
        Icon::Wave => {
            for k in [0.28, 0.56, 0.84] {
                let line = (0..=16)
                    .map(|i| {
                        let u = i as f32 / 16.0;
                        let y = k + 0.09 * (u * 2.0 * std::f32::consts::TAU).sin();
                        pos2(r.left() + w * u, r.top() + h * y)
                    })
                    .collect();
                p.add(Shape::line(line, stroke));
            }
        }
        Icon::Info => {
            let c0 = r.center();
            p.circle_stroke(c0, w * 0.45, stroke);
            p.circle_filled(c0 - vec2(0.0, h * 0.2), w * 0.06, c);
            p.line_segment([c0 - vec2(0.0, h * 0.04), c0 + vec2(0.0, h * 0.24)], stroke);
        }
        Icon::Feed => {
            let c0 = r.left_bottom() + vec2(w * 0.12, -h * 0.12);
            p.circle_filled(c0, w * 0.1, c);
            arc(p, c0, w * 0.45, -90.0, 0.0, stroke);
            arc(p, c0, w * 0.8, -90.0, 0.0, stroke);
        }
    }
}
