//! Rust, scene/petals.rs, "Kiraz yaprakları" manzarası — rüzgârda dönerek süzülen yapraklar, tepelerde çiçek açmış ağaçlar

use super::{dir, ground, pick, puff, ridge, soft_dot, veil, View};
use crate::theme::mix;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
struct Petal {
    at: Pos2,
    r: f32,
    turn: f32,
    /// havada takla: yaprağın bize dönük eni, -1..1
    flip: f32,
    alpha: f32,
}

fn petal(i: u32, area: Rect, time: f32) -> Petal {
    let near = pick(i, 41).powf(1.7);
    let edge = 40.0;
    let phase = pick(i, 42) * TAU;
    // süzülüş: her yaprak kendi ritminde sallanır, düşüşü de sallandıkça yavaşlayıp hızlanır
    let swing = time * (0.5 + 0.55 * pick(i, 43)) + phase;
    let fall = time * (13.0 + 32.0 * near) + (swing * 2.0).sin() * (3.0 + 5.0 * near);
    let drift = time * (11.0 + 26.0 * near) - swing.sin() * (16.0 + 26.0 * near);
    let (w, h) = (area.width() + 2.0 * edge, area.height() + 2.0 * edge);
    Petal {
        at: pos2(
            area.left() - edge + (pick(i, 44) * w - drift).rem_euclid(w),
            area.top() - edge + (pick(i, 45) * h + fall).rem_euclid(h),
        ),
        r: 3.6 + 6.4 * near,
        turn: phase + time * (pick(i, 46) - 0.5) * 1.1 + swing.cos() * 0.7,
        flip: (time * (0.7 + 1.1 * pick(i, 47)) + phase * 2.0).cos(),
        alpha: 0.5 + 0.4 * pick(i, 48),
    }
}

/// Yaprağın çevresi: dibi sivri, ucu çentikli
const SHAPE: [(f32, f32); 12] = [
    (0.0, 1.0),
    (-0.34, 0.62),
    (-0.58, 0.12),
    (-0.60, -0.36),
    (-0.38, -0.82),
    (-0.17, -0.94),
    (0.0, -0.68),
    (0.17, -0.94),
    (0.38, -0.82),
    (0.60, -0.36),
    (0.58, 0.12),
    (0.34, 0.62),
];

fn draw(m: &mut Mesh, f: &Petal, front: Color32, back: Color32, root: Color32) {
    // tam yandan bakınca bile ince bir çizgi kalsın
    let wide = f.flip.abs().max(0.16) * f.flip.signum();
    let (up, side) = (dir(f.turn), dir(f.turn + TAU / 4.0));
    let at = |(x, y): (f32, f32), grow: f32| -> Pos2 {
        let v: Vec2 = side * x * wide * f.r + up * y * f.r;
        f.at + v + v.normalized() * grow
    };
    let face = if f.flip > 0.0 { front } else { back };
    let n = m.vertices.len() as u32;
    let count = SHAPE.len() as u32;
    m.colored_vertex(at((0.0, 0.1), 0.0), veil(mix(face, root, 0.25), f.alpha));
    for q in SHAPE {
        // dibe doğru koyulaşır
        let c = mix(face, root, ((q.1 + 0.1) * 0.9).clamp(0.0, 0.85));
        m.colored_vertex(at(q, 0.0), veil(c, f.alpha));
        m.colored_vertex(at(q, 1.0), Color32::TRANSPARENT);
    }
    for k in 0..count {
        let (a, b) = (n + 1 + k * 2, n + 1 + (k + 1) % count * 2);
        m.add_triangle(n, a, b);
        m.add_triangle(a, a + 1, b);
        m.add_triangle(b, a + 1, b + 1);
    }
}

fn petals(p: &Painter, r: Rect, time: f32, dark: bool) {
    let c = Color32::from_rgb;
    let (front, back, root) = if dark {
        (c(255, 196, 216), c(236, 150, 184), c(214, 92, 140))
    } else {
        (c(255, 178, 204), c(246, 150, 184), c(226, 92, 142))
    };
    let n = (r.area() / 13_500.0).clamp(7.0, 110.0) as u32;
    let mut m = Mesh::default();
    for i in 0..n {
        draw(&mut m, &petal(i, r, time), front, back, root);
    }
    p.add(Shape::mesh(m));
}

pub(super) struct Bloom {
    pub wood: Color32,
    /// tacın gölgesi, gövdesi, ışık alan üstü
    pub crown: [Color32; 3],
}

pub(super) fn cherry_tree(p: &Painter, foot: Pos2, h: f32, i: u32, c: &Bloom) {
    let lean = (pick(i, 60) - 0.5) * h * 0.16;
    let fork = foot + vec2(lean * 0.6, -h * 0.42);
    p.line_segment([foot, fork], Stroke::new(h * 0.085, c.wood));
    for (k, a) in [-2.25f32, -1.5, -0.8].into_iter().enumerate() {
        let tip = fork + dir(a + 0.2 * (pick(i, 61 + k as u32) - 0.5)) * h * 0.34;
        p.line_segment([fork, tip], Stroke::new(h * 0.045, c.wood));
    }
    let mid = fork + vec2(lean * 0.4, -h * 0.26);
    let mut m = Mesh::default();
    for (layer, color) in c.crown.into_iter().enumerate() {
        let l = layer as f32;
        for k in 0..5u32 {
            let s = 70 + layer as u32 * 16 + k * 3;
            let a = TAU * (k as f32 + pick(i, s)) / 5.0;
            let far = h * (0.26 - 0.05 * l) * (0.6 + 0.5 * pick(i, s + 1));
            let at = mid + vec2(a.cos() * far * 1.25, a.sin() * far * 0.7 - h * 0.055 * l);
            let r = h * (0.21 - 0.035 * l) * (0.8 + 0.4 * pick(i, s + 2));
            puff(&mut m, at, vec2(r * 1.15, r), 0.62, color);
        }
    }
    p.add(Shape::mesh(m));
}

pub fn paint(p: &Painter, v: &View) {
    let r = v.rect;
    if v.has_land() {
        let (far, near, spot, bloom, k) = if v.dark {
            (
                v.land(122, 78, 112),
                v.land(188, 116, 148),
                v.land(255, 190, 212),
                Bloom {
                    wood: veil(v.land(44, 26, 36), 0.85),
                    crown: [
                        // yazıların arkasında kalabilir: çok parlamasın
                        veil(v.land(104, 50, 78), 0.72),
                        veil(v.land(150, 76, 110), 0.66),
                        veil(v.land(196, 118, 150), 0.5),
                    ],
                },
                1.0,
            )
        } else {
            (
                v.land(246, 208, 224),
                v.land(255, 236, 243),
                v.land(240, 140, 178),
                Bloom {
                    wood: veil(v.land(146, 106, 116), 0.8),
                    crown: [
                        veil(v.land(238, 158, 188), 0.72),
                        veil(v.land(250, 188, 210), 0.75),
                        veil(v.land(255, 222, 234), 0.75),
                    ],
                },
                1.7,
            )
        };
        let back = |x: f32| ridge(x, v.floor + 4.0, 86.0, 2.2);
        ground(p, r, back, veil(far, 0.36 * k), veil(far, 0.12 * k));
        let n = (r.width() / 132.0) as u32;
        for i in 0..n {
            if pick(i, 50) < 0.3 {
                continue;
            }
            let x = r.left() + (i as f32 + 0.2 + 0.6 * pick(i, 51)) * 132.0;
            cherry_tree(p, pos2(x, back(x) + 9.0), 62.0 + 46.0 * pick(i, 52), i, &bloom);
        }
        let front = |x: f32| ridge(x, v.floor + 6.0, 38.0, 4.4);
        ground(p, r, front, veil(near, 0.42 * k), veil(near, 0.2 * k));
        // yere düşmüş yapraklar
        let mut m = Mesh::default();
        for i in 0..(r.width() / 17.0) as u32 {
            let x = r.left() + pick(i, 55) * r.width();
            let y = front(x) + 3.0 + 16.0 * pick(i, 56);
            soft_dot(
                &mut m,
                pos2(x, y),
                1.8 + 1.4 * pick(i, 57),
                veil(spot, 0.35 + 0.3 * pick(i, 58)),
            );
        }
        p.add(Shape::mesh(m));
    }
    petals(p, r, v.time, v.dark);
}

pub fn preview(p: &Painter, r: Rect, dark: bool) {
    let c = Color32::from_rgb;
    let mut m = Mesh::default();
    for i in 0..11 {
        let f = Petal {
            at: r.min + vec2(pick(i, 30) * r.width(), pick(i, 31) * r.height()),
            r: 3.6 + 2.6 * pick(i, 32),
            turn: pick(i, 33) * TAU,
            flip: 0.45 + 0.55 * pick(i, 34),
            alpha: 0.95,
        };
        let front = if dark { c(255, 196, 216) } else { c(255, 170, 200) };
        draw(&mut m, &f, front, front, c(214, 92, 140));
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn petals_drift_down_and_stay_in_the_window() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
        for i in 0..110 {
            for t in [0.0, 12.5, 3_000.0, 36_000.0] {
                let f = petal(i, area, t);
                assert!(area.expand(40.5).contains(f.at), "{i} {t} {f:?}");
                assert!((-1.0..=1.0).contains(&f.flip));
            }
            // bir kare: sıçrama yok (kenardan dolanma dışında)
            let (a, b) = (petal(i, area, 80.0), petal(i, area, 80.033));
            let d = b.at - a.at;
            assert!(d.length() < 4.0 || d.length() > 700.0, "{i}: {d:?}");
            // uzun vadede aşağı ve sola
            let gone: f32 = (0..200)
                .map(|k| {
                    let t = k as f32 * 0.2;
                    let d = petal(i, area, t + 0.2).at.y - petal(i, area, t).at.y;
                    d.rem_euclid(880.0)
                })
                .map(|d| if d > 440.0 { d - 880.0 } else { d })
                .sum();
            assert!(gone > 400.0, "{i}: {gone}");
        }
    }

    #[test]
    fn drawn_shape_is_closed_and_finite() {
        let mut m = Mesh::default();
        for k in 0..40 {
            let f = Petal {
                at: pos2(100.0, 100.0),
                r: 8.0,
                turn: k as f32 * 0.3,
                flip: (k as f32 * 0.31).cos(),
                alpha: 0.8,
            };
            draw(&mut m, &f, Color32::WHITE, Color32::WHITE, Color32::RED);
        }
        assert!(m.is_valid());
        assert!(m
            .vertices
            .iter()
            .all(|v| v.pos.is_finite() && v.pos.distance(pos2(100.0, 100.0)) < 11.0));
    }
}
