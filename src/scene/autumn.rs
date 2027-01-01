//! Rust, scene/autumn.rs, "Sonbahar" manzarası — sallanarak düşen çınar, kayın ve mabet ağacı yaprakları, kızıl
//! tepeler, alçak güneş ve ara sıra geçen göçmen kuşlar

use super::petals::{cherry_tree, Bloom};
use super::{dir, ground, light, pick, puff, ribbon, ridge, soft_dot, veil, View};
use crate::theme::mix;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};
use std::f32::consts::TAU;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Çınar yaprağının sağ yarısı, saptan uca (sol yarı aynası)
const MAPLE: [(f32, f32); 11] = [
    (0.05, 0.60),
    (0.20, 0.52),
    (0.56, 0.62),
    (0.47, 0.38),
    (0.98, 0.14),
    (0.74, 0.00),
    (0.84, -0.36),
    (0.44, -0.20),
    (0.40, -0.52),
    (0.19, -0.44),
    (0.0, -1.0),
];
const BEECH: [(f32, f32); 7] = [
    (0.03, 0.72),
    (0.30, 0.44),
    (0.46, 0.10),
    (0.45, -0.24),
    (0.32, -0.58),
    (0.15, -0.84),
    (0.0, -1.0),
];
const GINKGO: [(f32, f32); 7] = [
    (0.04, 0.55),
    (0.30, 0.14),
    (0.86, -0.28),
    (0.80, -0.56),
    (0.46, -0.72),
    (0.10, -0.66),
    (0.0, -0.48),
];

#[derive(Clone, Copy, Debug)]
struct Leaf {
    at: Pos2,
    r: f32,
    turn: f32,
    /// bize dönük eni, -1..1
    flip: f32,
    kind: u32,
}

fn leaf(i: u32, area: Rect, time: f32) -> Leaf {
    let near = pick(i, 1).powf(1.6);
    let edge = 46.0;
    let phase = pick(i, 2) * TAU;
    // sarkaç gibi iner: yanlara giderken yavaşlar, ortada hızlanır
    let swing = time * (0.55 + 0.45 * pick(i, 3)) + phase;
    let wide = 26.0 + 34.0 * near;
    let fall = time * (16.0 + 30.0 * near) - (swing * 2.0).cos() * (5.0 + 6.0 * near);
    let drift = time * (5.0 + 13.0 * near) - swing.sin() * wide;
    let (w, h) = (area.width() + 2.0 * edge, area.height() + 2.0 * edge);
    Leaf {
        at: pos2(
            area.left() - edge + (pick(i, 4) * w - drift).rem_euclid(w),
            area.top() - edge + (pick(i, 5) * h + fall).rem_euclid(h),
        ),
        r: 7.0 + 9.0 * near,
        turn: phase + swing.cos() * 1.1 + time * (pick(i, 6) - 0.5) * 0.5,
        // yan durduğu an kısa sürer
        flip: {
            let f = (time * (0.5 + 0.7 * pick(i, 7)) + phase * 3.0).cos();
            f.signum() * f.abs().powf(0.55)
        },
        kind: (pick(i, 8) * 3.0) as u32,
    }
}

fn draw(m: &mut Mesh, f: &Leaf, c: Color32, a: f32) {
    let half: &[(f32, f32)] = match f.kind {
        0 => &MAPLE,
        1 => &BEECH,
        _ => &GINKGO,
    };
    let wide = f.flip.abs().max(0.14) * f.flip.signum();
    let (up, side) = (dir(f.turn + TAU / 4.0), dir(f.turn));
    let at = |x: f32, y: f32, grow: f32| -> Pos2 {
        let v: Vec2 = side * x * wide * f.r + up * y * f.r;
        f.at + v + v.normalized() * grow
    };
    // arka yüz daha soluk
    let c = if f.flip < 0.0 {
        mix(c, rgb(120, 84, 60), 0.35)
    } else {
        c
    };
    let (vein, tip) = (mix(c, Color32::BLACK, 0.34), mix(c, rgb(255, 214, 120), 0.28));
    let n = m.vertices.len() as u32;
    m.colored_vertex(at(0.0, 0.1, 0.0), veil(vein, a));
    let left = half.iter().rev().skip(1).map(|(x, y)| (-x, *y));
    let outline: Vec<(f32, f32)> = half.iter().copied().chain(left).collect();
    for (x, y) in &outline {
        let far = (x * x + y * y).sqrt().min(1.0);
        m.colored_vertex(at(*x, *y, 0.0), veil(mix(c, tip, far), a));
        m.colored_vertex(at(*x, *y, 0.9), Color32::TRANSPARENT);
    }
    let count = outline.len() as u32;
    for k in 0..count {
        let (p, q) = (n + 1 + k * 2, n + 1 + (k + 1) % count * 2);
        m.add_triangle(n, p, q);
        m.add_triangle(p, p + 1, q);
        m.add_triangle(q, p + 1, q + 1);
    }
    // sap ve orta damar
    let line = veil(vein, a * 0.9);
    ribbon(
        m,
        &[at(0.0, 1.15, 0.0), at(0.02, 0.5, 0.0), at(0.0, -0.7, 0.0)],
        (f.r * 0.12, 0.3),
        line,
        line,
    );
}

const TINTS: [Color32; 6] = [
    rgb(232, 92, 44),
    rgb(244, 148, 42),
    rgb(250, 194, 66),
    rgb(198, 58, 44),
    rgb(176, 96, 48),
    rgb(224, 120, 60),
];

/// V biçiminde bir sürü; `t` 0..1 boyunca ekranı geçer
fn flock(m: &mut Mesh, r: Rect, sky: f32, t: f32, time: f32, i: u32, c: Color32) {
    let way = if pick(i, 31) < 0.5 { 1.0 } else { -1.0 };
    let x = r.center().x + way * (t - 0.5) * (r.width() + 320.0);
    let head = pos2(
        x,
        r.top() + sky * (0.16 + 0.16 * pick(i, 32)) + (t * 5.0).sin() * 12.0,
    );
    for k in 0..9u32 {
        let arm = if k % 2 == 0 { 1.0 } else { -1.0 };
        let row = k.div_ceil(2) as f32;
        let wob = (time * 0.8 + k as f32 * 1.7).sin() * 2.5;
        let at = head + vec2(-way * row * 20.0, arm * row * 9.5 + wob);
        let up = (time * 5.2 + k as f32 * 0.9).sin() * 4.2;
        for s in [-1.0, 1.0] {
            let wing = [
                at,
                at + vec2(s * 4.5, -2.0 - up * 0.55),
                at + vec2(s * 9.5, 0.6 - up),
            ];
            ribbon(m, &wing, (2.1, 0.5), c, c);
        }
    }
}

fn sun(p: &Painter, c: Pos2, r: f32, dark: bool, power: f32) {
    let mut m = Mesh::default();
    if dark {
        for (k, a) in [(7.5, 0.11), (3.6, 0.14), (1.9, 0.18)] {
            puff(&mut m, c, vec2(r, r) * k, 0.06, light(rgb(255, 126, 60), a));
        }
        puff(&mut m, c, vec2(r, r), 0.95, veil(rgb(255, 176, 104), power));
    } else {
        for (k, a) in [(7.5, 0.22), (3.6, 0.28), (1.0, 0.75)] {
            puff(&mut m, c, vec2(r, r) * k, 0.1, veil(rgb(255, 214, 140), a));
        }
    }
    p.add(Shape::mesh(m));
}

pub fn paint(p: &Painter, v: &View) {
    let r = v.rect;
    let sky = v.floor - r.top();
    if v.has_land() {
        let size = (sky * 0.055).clamp(22.0, 44.0);
        sun(
            p,
            pos2(r.left() + r.width() * 0.74, v.floor - 128.0),
            size,
            v.dark,
            v.bright(0.85, 0.6),
        );
        // her yarım dakikada bir sürü geçer
        const EVERY: f32 = 31.0;
        let (i, t) = ((v.time / EVERY).floor(), (v.time / EVERY).fract());
        let mut m = Mesh::default();
        let bird = if v.dark {
            veil(rgb(255, 206, 170), 0.5)
        } else {
            veil(rgb(120, 84, 70), 0.62)
        };
        flock(&mut m, r, sky, t * 1.25 - 0.1, v.time, i as u32, bird);
        p.add(Shape::mesh(m));
        let (far, mid, near) = if v.dark {
            (v.land(104, 56, 54), v.land(78, 40, 38), v.land(58, 32, 30))
        } else {
            (
                v.land(246, 208, 176),
                v.land(242, 190, 146),
                v.land(236, 178, 126),
            )
        };
        let hills = |x: f32| ridge(x, v.floor - 24.0, 108.0, 0.9);
        ground(p, r, hills, veil(far, 0.5), veil(far, 0.22));
        let back = |x: f32| ridge(x, v.floor + 2.0, 82.0, 2.6);
        ground(p, r, back, veil(mid, 0.86), veil(mid, 0.6));
        let n = (r.width() / 96.0) as u32;
        for i in 0..n {
            if pick(i, 41) < 0.26 {
                continue;
            }
            let x = r.left() + (i as f32 + 0.15 + 0.7 * pick(i, 42)) * 96.0;
            let tint = TINTS[(pick(i, 43) * 6.0) as usize % 6];
            let paint = |t: f32, a: f32| {
                let c = if v.dark {
                    mix(tint, rgb(40, 16, 18), 0.62 - t)
                } else {
                    mix(tint, Color32::WHITE, 0.18 + t)
                };
                veil(v.land(c.r(), c.g(), c.b()), a)
            };
            let bloom = Bloom {
                wood: veil(
                    if v.dark {
                        v.land(40, 24, 22)
                    } else {
                        v.land(140, 100, 80)
                    },
                    0.9,
                ),
                crown: [paint(0.0, 0.8), paint(0.14, 0.72), paint(0.30, 0.6)],
            };
            let h = 54.0 + 58.0 * pick(i, 44);
            cherry_tree(p, pos2(x, back(x) + 8.0), h, i + 300, &bloom);
        }
        let front = |x: f32| ridge(x, v.floor + 6.0, 36.0, 4.1);
        ground(p, r, front, near, near);
        // yerdeki yapraklar
        let mut m = Mesh::default();
        for i in 0..(r.width() / 9.0) as u32 {
            let x = r.left() + pick(i, 51) * r.width();
            let y = front(x) + 2.0 + 20.0 * pick(i, 52).powf(1.4);
            let c = TINTS[(pick(i, 53) * 6.0) as usize % 6];
            let c = if v.dark { mix(c, near, 0.35) } else { c };
            puff(
                &mut m,
                pos2(x, y),
                vec2(3.6, 1.7) * (0.7 + 0.6 * pick(i, 54)),
                0.7,
                veil(c, 0.8),
            );
        }
        p.add(Shape::mesh(m));
    }
    let n = (r.area() / 17_000.0).clamp(7.0, 84.0) as u32;
    let mut m = Mesh::default();
    for i in 0..n {
        let c = TINTS[(pick(i, 9) * 6.0) as usize % 6];
        draw(&mut m, &leaf(i, r, v.time), c, if v.dark { 0.84 } else { 0.92 });
    }
    // ışıkta uçuşan toz
    for i in 0..(r.width() / 42.0) as u32 {
        let y = (pick(i, 61) * sky - v.time * (2.0 + 4.0 * pick(i, 62))).rem_euclid(sky);
        let x = pick(i, 63) * r.width() + (v.time * 0.2 + pick(i, 64) * TAU).sin() * 16.0;
        let c = if v.dark {
            light(rgb(255, 190, 120), 0.3 * pick(i, 65))
        } else {
            veil(rgb(255, 236, 190), 0.6 * pick(i, 65))
        };
        soft_dot(&mut m, pos2(r.left() + x, r.top() + y), 1.7, c);
    }
    p.add(Shape::mesh(m));
}

pub fn preview(p: &Painter, r: Rect, dark: bool) {
    sun(
        p,
        pos2(r.left() + r.width() * 0.24, r.top() + r.height() * 0.44),
        8.0,
        dark,
        0.8,
    );
    let mut m = Mesh::default();
    for i in 0..8 {
        let f = Leaf {
            at: r.min + vec2(pick(i, 30), pick(i, 31)) * r.size(),
            r: 5.2 + 3.0 * pick(i, 32),
            turn: pick(i, 33) * TAU,
            flip: 0.6 + 0.4 * pick(i, 34),
            kind: i % 3,
        };
        draw(&mut m, &f, TINTS[i as usize % 6], 0.95);
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_sink_and_stay_in_the_window() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
        for i in 0..84 {
            for t in [0.0, 44.0, 36_000.0] {
                let f = leaf(i, area, t);
                assert!(area.expand(46.5).contains(f.at) && f.kind < 3 && f.flip.abs() <= 1.0);
            }
            let (a, b) = (leaf(i, area, 80.0), leaf(i, area, 80.033));
            let d = b.at - a.at;
            assert!(d.length() < 5.0 || d.length() > 700.0, "{i}: {d:?}");
        }
    }

    #[test]
    fn leaf_shapes_are_finite() {
        let mut m = Mesh::default();
        for k in 0..30 {
            let f = Leaf {
                at: pos2(60.0, 60.0),
                r: 10.0,
                turn: k as f32,
                flip: (k as f32 * 0.4).cos(),
                kind: k % 3,
            };
            draw(&mut m, &f, Color32::RED, 1.0);
        }
        assert!(m.is_valid());
        assert!(m
            .vertices
            .iter()
            .all(|v| v.pos.is_finite() && v.pos.distance(pos2(60.0, 60.0)) < 14.0));
    }
}
