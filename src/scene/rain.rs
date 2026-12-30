//! Rust, scene/rain.rs, "Camda yağmur" manzarası — ıslak camın arkasında bulanık şehir ışıkları, camda duran damlalar,
//! arada takıla takıla süzülüp iz bırakanlar

use super::{dir, light, pick, puff, smooth, soft_dot, streak, veil, View};
use crate::theme::mix;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};
use std::f32::consts::TAU;

/// Bir şey `every` saniyede bir yeniden doğar: kaçıncı kez ve ömrünün neresinde (0..1)
fn life(i: u32, salt: u32, time: f32, every: (f32, f32)) -> (u32, f32) {
    let len = every.0 + (every.1 - every.0) * pick(i, salt);
    let t = time / len + pick(i, salt + 1) * 7.0;
    (t.floor() as u32, t.fract())
}

/// Takıla takıla inen damlanın aldığı yol: hep ileri, ama kimi yerde neredeyse durur
fn slide(u: f32, stops: f32) -> f32 {
    u + 0.92 * (TAU * stops * u).sin() / (TAU * stops)
}

#[derive(Clone, Copy)]
struct Glass {
    top: Color32,
    bottom: Color32,
    mid: Color32,
    shine: Color32,
}

fn glass(dark: bool) -> Glass {
    let c = Color32::from_rgb;
    if dark {
        Glass {
            top: veil(c(2, 6, 12), 0.5),
            bottom: veil(c(190, 214, 240), 0.55),
            mid: veil(c(120, 150, 186), 0.13),
            shine: veil(Color32::WHITE, 0.85),
        }
    } else {
        Glass {
            top: veil(c(84, 108, 140), 0.42),
            bottom: veil(Color32::WHITE, 0.95),
            mid: veil(c(190, 208, 228), 0.35),
            shine: veil(Color32::WHITE, 1.0),
        }
    }
}

/// Camdaki damla: arkasındaki dünyayı baş aşağı gösterir, o yüzden üstü koyu altı açıktır
fn droplet(m: &mut Mesh, at: Pos2, r: Vec2, g: &Glass, a: f32) {
    let sides = if r.y < 2.4 { 8 } else { 14u32 };
    let n = m.vertices.len() as u32;
    let fade = |c: Color32| mix(Color32::TRANSPARENT, c, a);
    m.colored_vertex(at, fade(g.mid));
    for k in 0..sides {
        let d = dir(k as f32 / sides as f32 * TAU);
        let rim = mix(g.top, g.bottom, smooth(d.y * 0.6 + 0.5));
        m.colored_vertex(at + d * r * 0.62, fade(mix(g.mid, rim, 0.45)));
        m.colored_vertex(at + d * r, fade(rim));
        m.colored_vertex(at + d * (r + vec2(0.9, 0.9)), Color32::TRANSPARENT);
    }
    for k in 0..sides {
        let (a, b) = (n + 1 + k * 3, n + 1 + (k + 1) % sides * 3);
        m.add_triangle(n, a, b);
        for q in 0..2 {
            m.add_triangle(a + q, a + 1 + q, b + q);
            m.add_triangle(b + q, a + 1 + q, b + 1 + q);
        }
    }
    if r.y > 1.7 {
        soft_dot(m, at + vec2(-0.30 * r.x, -0.36 * r.y), r.x * 0.42, fade(g.shine));
    }
}

fn resting(m: &mut Mesh, r: Rect, time: f32, g: &Glass) {
    let n = (r.area() / 7_200.0).clamp(8.0, 200.0) as u32;
    for i in 0..n {
        let (born, u) = life(i, 110, time, (20.0, 56.0));
        let s = i.wrapping_mul(131).wrapping_add(born.wrapping_mul(7919));
        let at = pos2(
            r.left() + pick(s, 112) * r.width(),
            r.top() + pick(s, 113) * r.height(),
        );
        // yağmur çarptıkça büyür, sonunda kurur
        let size = (1.2 + 4.4 * pick(s, 114).powi(3)) * (0.55 + 0.45 * smooth(u * 2.5));
        let a = smooth(u / 0.015) * smooth((1.0 - u) / 0.08);
        droplet(
            m,
            at,
            vec2(size, size * (1.05 + 0.3 * pick(s, 115))),
            g,
            a * (0.55 + 0.45 * pick(s, 116)),
        );
    }
}

fn running(m: &mut Mesh, r: Rect, time: f32, g: &Glass, dark: bool) {
    let n = (r.width() / 95.0).clamp(2.0, 20.0) as u32;
    let tall = r.height() + 90.0;
    for i in 0..n {
        let (born, u) = life(i, 120, time, (15.0, 34.0));
        let s = i.wrapping_mul(257).wrapping_add(born.wrapping_mul(6007));
        let stops = 2.0 + (pick(s, 122) * 4.0).floor();
        let done = slide(u, stops);
        let bend = pick(s, 123) * TAU;
        let place = |go: f32| {
            let y = r.top() - 30.0 + tall * go;
            let x = r.left() + pick(s, 124) * r.width() + 5.0 * (y * 0.013 + bend).sin();
            pos2(x, y)
        };
        let size = 2.9 + 2.6 * pick(s, 125);
        let head = place(done);
        // ıslak iz ve izde kalan boncuklar: boncuklar camda durur, damla geçtikten sonra kurur
        const WET: f32 = 0.24;
        let wet = veil(
            if dark {
                Color32::from_rgb(170, 200, 232)
            } else {
                Color32::WHITE
            },
            0.12,
        );
        streak(m, place((done - 0.10).max(0.0)), head, size * 1.7, wet);
        const GAP: f32 = 0.0135;
        let last = (done / GAP) as u32;
        let first = ((done - WET).max(0.0) / GAP) as u32;
        for j in first..last {
            let go = j as f32 * GAP;
            let b = s.wrapping_add(j.wrapping_mul(37));
            if pick(b, 126) < 0.25 {
                continue;
            }
            let dry = 1.0 - (done - go) / WET;
            let q = size * (0.16 + 0.26 * pick(b, 127)) * (0.6 + 0.4 * dry);
            droplet(
                m,
                place(go) + vec2((pick(b, 128) - 0.5) * size * 0.5, 0.0),
                vec2(q, q),
                g,
                dry.clamp(0.0, 1.0) * 0.8,
            );
        }
        // hızlanınca uzar
        let speed = 1.0 + 0.92 * (TAU * stops * u).cos();
        droplet(m, head, vec2(size, size * (1.12 + 0.24 * speed)), g, 1.0);
    }
}

fn falling(m: &mut Mesh, r: Rect, time: f32, dark: bool) {
    let c = if dark {
        Color32::from_rgb(174, 204, 238)
    } else {
        Color32::from_rgb(112, 142, 180)
    };
    let n = (r.area() / 10_500.0).clamp(6.0, 130.0) as u32;
    for i in 0..n {
        let near = pick(i, 130);
        let h = r.height() + 80.0;
        let y = (pick(i, 131) * h + time * (520.0 + 460.0 * near)).rem_euclid(h);
        let x = pick(i, 132) * (r.width() + 120.0) - y * 0.09;
        let head = r.min + vec2(x, y - 40.0);
        let len = 15.0 + 24.0 * near;
        streak(
            m,
            head - vec2(-0.09, 1.0) * len,
            head,
            0.9 + 0.7 * near,
            veil(c, 0.07 + 0.13 * near),
        );
    }
}

/// Uzaktaki şehir: silüet, pencereler ve ıslak camda dağılan ışık yuvarları
fn city(p: &Painter, v: &View) {
    let r = v.rect;
    let c = Color32::from_rgb;
    let warm = [c(255, 158, 52), c(255, 112, 40), c(255, 196, 96)];
    let cool = [c(64, 140, 255), c(60, 204, 255), c(255, 70, 104)];
    let (wall, k) = if v.dark {
        (v.land(26, 38, 56), 1.0)
    } else {
        (v.land(182, 198, 218), 0.8)
    };
    let mut m = Mesh::default();
    let base = r.bottom();
    let mut x = r.left() - 20.0;
    let mut i = 0u32;
    while x < r.right() && i < 200 {
        let w = 44.0 + 74.0 * pick(i, 140);
        let h = 50.0 + 150.0 * pick(i, 141).powf(1.6);
        let top = v.floor - h;
        // buğulu cam: çatı çizgisi yumuşak
        let n = m.vertices.len() as u32;
        let (a, b) = (veil(wall, 0.62 * k), veil(wall, 0.34 * k));
        for (y, col) in [(top - 5.0, Color32::TRANSPARENT), (top + 5.0, a), (base, b)] {
            m.colored_vertex(pos2(x, y), col);
            m.colored_vertex(pos2(x + w, y), col);
        }
        for q in [0, 2] {
            m.add_triangle(n + q, n + q + 1, n + q + 2);
            m.add_triangle(n + q + 1, n + q + 3, n + q + 2);
        }
        let (cols, rows) = ((w / 13.0) as u32, (h / 17.0) as u32);
        for j in 0..cols * rows {
            let s = i * 509 + j;
            if pick(s, 142) > 0.2 {
                continue;
            }
            // arada bir pencerenin ışığı söner ya da yanar
            let on = (v.time * 0.03 + pick(s, 143) * 5.0).fract() < 0.8;
            let at = pos2(
                x + 9.0 + (j % cols) as f32 * 13.0,
                top + 13.0 + (j / cols) as f32 * 17.0,
            );
            if on && at.y < v.floor - 4.0 {
                let glow = warm[(pick(s, 144) * 2.99) as usize];
                let a = 0.22 + 0.4 * pick(s, 145);
                let col = if v.dark {
                    light(glow, a)
                } else {
                    veil(mix(glow, Color32::WHITE, 0.3), a)
                };
                puff(&mut m, at, vec2(3.4, 4.2), 0.35, col);
            }
        }
        x += w + 3.0 * pick(i, 146);
        i += 1;
    }
    let n = (r.width() / 58.0).clamp(4.0, 34.0) as u32;
    for i in 0..n {
        let from = pick(i, 150) * (r.width() + 160.0);
        // kimi ışıklar yavaşça kayar: geçen arabalar
        let car = if pick(i, 151) < 0.4 {
            v.time * (4.0 + 9.0 * pick(i, 152))
        } else {
            0.0
        };
        let at = pos2(
            r.left() - 80.0 + (from + car).rem_euclid(r.width() + 160.0),
            v.floor - 16.0 - 190.0 * pick(i, 153).powf(1.8),
        );
        let size = 11.0 + 25.0 * pick(i, 154);
        let glow = if pick(i, 155) < 0.62 { warm } else { cool }[(pick(i, 156) * 2.99) as usize];
        let breath = 0.85 + 0.15 * (v.time * (0.2 + 0.3 * pick(i, 157)) + i as f32).sin();
        let a = (0.13 + 0.15 * pick(i, 158)) * breath;
        let col = if v.dark {
            light(glow, a)
        } else {
            veil(mix(glow, Color32::WHITE, 0.35), a * 1.8)
        };
        puff(&mut m, at, vec2(size, size), 0.84, col);
    }
    p.add(Shape::mesh(m));
}

pub fn paint(p: &Painter, v: &View) {
    if v.has_land() {
        city(p, v);
    }
    let g = glass(v.dark);
    let mut m = Mesh::default();
    falling(&mut m, v.rect, v.time, v.dark);
    resting(&mut m, v.rect, v.time, &g);
    running(&mut m, v.rect, v.time, &g, v.dark);
    p.add(Shape::mesh(m));
}

pub fn preview(p: &Painter, r: Rect, dark: bool) {
    let g = glass(dark);
    let mut m = Mesh::default();
    for i in 0..19 {
        let at = r.min + vec2(pick(i, 30) * r.width(), pick(i, 31) * r.height());
        let size = 1.5 + 2.6 * pick(i, 32).powi(2);
        droplet(&mut m, at, vec2(size, size * 1.15), &g, 1.0);
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_drop_never_climbs() {
        for stops in 2..6 {
            let mut last = 0.0;
            for k in 0..=2000 {
                let go = slide(k as f32 / 2000.0, stops as f32);
                assert!(go >= last - 1e-5, "{stops} {k}");
                last = go;
            }
            assert!((last - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn meshes_are_sound_at_any_time() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
        for t in [0.0, 7.3, 999.0, 36_000.0] {
            for dark in [true, false] {
                let g = glass(dark);
                let mut m = Mesh::default();
                falling(&mut m, r, t, dark);
                resting(&mut m, r, t, &g);
                running(&mut m, r, t, &g, dark);
                assert!(m.is_valid());
                assert!(m.vertices.iter().all(|v| v.pos.is_finite()));
                assert!(m.vertices.len() < 20_000, "{}", m.vertices.len());
            }
        }
    }

    #[test]
    fn a_reborn_drop_lands_elsewhere() {
        let mut m = 0;
        for i in 0..50 {
            let (a, _) = life(i, 110, 10.0, (20.0, 56.0));
            let (b, u) = life(i, 110, 10.0 + 60.0, (20.0, 56.0));
            assert!((0.0..1.0).contains(&u));
            m += (a != b) as u32;
        }
        assert_eq!(m, 50);
    }
}
