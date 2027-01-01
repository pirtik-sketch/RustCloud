//! Rust, scene/space.rs, "Uzay" manzarası — ağır ağır dönen sarmal gökada, üç derinlikte yıldızlar, halkalı gezegen ve
//! altta kraterli ay toprağı

use super::{blend, dir, falling_star, ground, light, pick, puff, soft_dot, veil, View};
use crate::theme::mix;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};
use std::f32::consts::{PI, TAU};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Koyuda ışık ekler, açıkta boyar
fn ink(c: Color32, a: f32, dark: bool) -> Color32 {
    if dark {
        light(c, a)
    } else {
        veil(c, a)
    }
}

fn stars(p: &Painter, r: Rect, sky: f32, time: f32, dark: bool) {
    let mut m = Mesh::default();
    let n = (r.width() * sky / 5_200.0).clamp(24.0, 260.0) as u32;
    for i in 0..n {
        // yakındakiler daha iri, daha hızlı kayar
        let near = pick(i, 1).powi(3);
        let x = (pick(i, 2) * r.width() - time * (0.5 + 3.0 * near)).rem_euclid(r.width());
        let at = pos2(r.left() + x, r.top() + pick(i, 3) * sky);
        let blink = 0.68 + 0.32 * (time * (0.4 + 1.5 * pick(i, 4)) + pick(i, 5) * TAU).sin();
        let tint = match (pick(i, 6) * 5.0) as u32 {
            0 => rgb(255, 214, 180),
            1 => rgb(186, 204, 255),
            _ => rgb(236, 240, 255),
        };
        let c = if dark {
            light(tint, blink * (0.3 + 0.6 * pick(i, 7)))
        } else {
            veil(rgb(128, 116, 198), blink * (0.2 + 0.35 * pick(i, 7)))
        };
        soft_dot(&mut m, at, 1.3 + 2.2 * near, c);
    }
    p.add(Shape::mesh(m));
}

/// Gökada yıldızının kol üstündeki yeri: merkezden uzaklığı (0..1) ve açısı
fn on_arm(i: u32) -> (f32, f32) {
    let far = 0.06 + 0.94 * pick(i, 11).powf(0.85);
    let spread = (pick(i, 12) + pick(i, 13) + pick(i, 14) - 1.5) * (0.95 - 0.5 * far);
    (far, (i % 2) as f32 * PI + 2.3 * (far + 0.03).ln() + spread)
}

struct Disc {
    c: Pos2,
    r: f32,
    turn: f32,
}

impl Disc {
    /// Yana yatmış dairenin üstündeki nokta
    fn at(&self, far: f32, a: f32) -> Pos2 {
        let v = dir(a + self.turn) * far * self.r;
        let (x, y) = (v.x, v.y * 0.40);
        let (s, c) = (-0.38f32).sin_cos();
        self.c + vec2(x * c - y * s, x * s + y * c)
    }
}

fn galaxy(p: &Painter, d: &Disc, dark: bool, power: f32) {
    let mut m = Mesh::default();
    let (cool, warm, rose) = if dark {
        (rgb(118, 142, 255), rgb(255, 222, 186), rgb(255, 104, 190))
    } else {
        (rgb(140, 124, 232), rgb(255, 190, 140), rgb(242, 130, 190))
    };
    // kolların bulutu
    for i in 0..150 {
        let (far, a) = on_arm(i + 4000);
        let c = mix(warm, cool, (far * 1.7).min(1.0));
        let size = d.r * (0.10 + 0.09 * pick(i, 21)) * (0.7 + 0.5 * far);
        let dim = (1.0 - far * 0.55) * 0.046 * power;
        let at = d.at(far, a);
        puff(&mut m, at, vec2(size * 1.3, size * 0.8), 0.15, ink(c, dim, dark));
        if pick(i, 22) > 0.88 && far > 0.25 {
            puff(
                &mut m,
                at,
                vec2(size, size * 0.7) * 0.5,
                0.1,
                ink(rose, 0.13 * power, dark),
            );
        }
    }
    for (size, a) in [(0.62, 0.10), (0.34, 0.20), (0.17, 0.42)] {
        let r = d.r * size;
        puff(&mut m, d.c, vec2(r, r * 0.62), 0.05, ink(warm, a * power, dark));
    }
    let n = (d.r * 2.1).clamp(160.0, 680.0) as u32;
    for i in 0..n {
        let (far, a) = on_arm(i);
        let c = mix(warm, cool, (far * 1.5).min(1.0));
        let c = mix(c, Color32::WHITE, if dark { 0.35 } else { 0.0 });
        let size = 0.9 + 1.5 * pick(i, 23).powi(5);
        let a_ = (0.24 + 0.5 * pick(i, 24)) * (1.0 - 0.45 * far) * power;
        soft_dot(&mut m, d.at(far, a), size, ink(c, a_, dark));
    }
    p.add(Shape::mesh(m));
}

/// Halkanın arka ya da ön yarısı
fn ring(m: &mut Mesh, c: Pos2, r: f32, front: bool, colors: [Color32; 3]) {
    let tilt = -0.32f32;
    let (s, co) = tilt.sin_cos();
    let at = |far: f32, a: f32| {
        let (x, y) = (a.cos() * far * r, a.sin() * far * r * 0.26);
        c + vec2(x * co - y * s, x * s + y * co)
    };
    const STEPS: u32 = 48;
    // (iç, dış, renk): aralarında ince boşluk
    for (lo, hi, color) in [
        (1.32, 1.56, colors[0]),
        (1.60, 1.86, colors[1]),
        (1.91, 2.10, colors[2]),
    ] {
        let n = m.vertices.len() as u32;
        for k in 0..=STEPS {
            let a = PI * k as f32 / STEPS as f32 + if front { 0.0 } else { PI };
            m.colored_vertex(at(lo, a), color);
            m.colored_vertex(at(hi, a), color);
            if k > 0 {
                let b = n + k * 2;
                m.add_triangle(b - 2, b - 1, b);
                m.add_triangle(b, b - 1, b + 1);
            }
        }
    }
}

/// Işığı sol üstten alan küre: kuşaklı, gölgeye doğru kararan
fn globe(m: &mut Mesh, c: Pos2, r: f32, time: f32, day: Color32, band: Color32, night: Color32, a: f32) {
    const RINGS: u32 = 9;
    const SIDES: u32 = 40;
    let sun = vec2(-0.62, -0.56);
    let shade = |v: Vec2| {
        let z = (1.0 - v.length_sq()).max(0.0).sqrt();
        let lit = (v.dot(sun) + z * 0.55 + 0.12).clamp(0.0, 1.0);
        // kuşaklar halkayla aynı eğimde, yavaşça akar
        let h = v.y * 0.95 + v.x * 0.32;
        let wave = 0.5 + 0.5 * (h * 15.0 + 0.5 * (v.x * 5.0 + time * 0.05).sin()).sin();
        mix(night, mix(day, band, wave * 0.6), lit)
    };
    let mid = m.vertices.len() as u32;
    m.colored_vertex(c, veil(shade(Vec2::ZERO), a));
    for k in 1..=RINGS + 1 {
        for s in 0..SIDES {
            let d = dir(s as f32 / SIDES as f32 * TAU);
            // son halka kenarı yumuşatır
            let (v, soft) = match k {
                k if k > RINGS => (d, true),
                k => (d * (k as f32 / RINGS as f32), false),
            };
            let at = c + v * r + if soft { d * 1.2 } else { Vec2::ZERO };
            let color = if soft {
                Color32::TRANSPARENT
            } else {
                veil(shade(v), a)
            };
            m.colored_vertex(at, color);
        }
    }
    for s in 0..SIDES {
        let t = (s + 1) % SIDES;
        m.add_triangle(mid, mid + 1 + s, mid + 1 + t);
        for k in 0..RINGS {
            let (a, b) = (mid + 1 + k * SIDES, mid + 1 + (k + 1) * SIDES);
            m.add_triangle(a + s, b + s, a + t);
            m.add_triangle(a + t, b + s, b + t);
        }
    }
}

fn planet(p: &Painter, c: Pos2, r: f32, time: f32, dark: bool, a: f32) {
    let mut m = Mesh::default();
    let (day, band, night, rings) = if dark {
        (
            rgb(238, 178, 140),
            rgb(196, 112, 128),
            rgb(28, 20, 52),
            [rgb(214, 180, 176), rgb(168, 134, 170), rgb(120, 104, 158)],
        )
    } else {
        (
            rgb(255, 214, 186),
            rgb(246, 176, 176),
            rgb(190, 168, 226),
            [rgb(226, 196, 210), rgb(208, 184, 226), rgb(194, 184, 236)],
        )
    };
    let rings = rings.map(|c| veil(c, 0.46 * a));
    if dark {
        puff(
            &mut m,
            c,
            vec2(r, r) * 2.4,
            0.2,
            light(rgb(120, 80, 150), 0.14 * a),
        );
    }
    ring(&mut m, c, r, false, rings);
    globe(&mut m, c, r, time, day, band, night, a);
    ring(&mut m, c, r, true, rings);
    // küçük uydu, halkanın düzleminde dolanır
    let t = time * 0.045 + 0.8;
    let at = c + vec2(t.cos() * r * 2.9, t.sin() * r * 0.9 - t.cos() * r * 0.95);
    let behind = t.sin() < 0.0 && at.distance(c) < r;
    if !behind {
        globe(&mut m, at, r * 0.13, 0.0, day, day, night, a);
    }
    p.add(Shape::mesh(m));
}

/// Ay toprağının üst çizgisi
fn soil(x: f32, base: f32) -> f32 {
    base - 30.0 - 12.0 * (x * 0.0052 + 0.6).sin() - 6.0 * (x * 0.0171 + 2.0).sin() - 1.6 * (x * 0.061).sin()
}

fn moon(p: &Painter, v: &View) {
    let (top, foot, dip, rim) = if v.dark {
        (
            v.land(74, 72, 104),
            v.land(28, 26, 48),
            v.land(34, 32, 58),
            v.land(140, 136, 176),
        )
    } else {
        (
            v.land(226, 220, 242),
            v.land(206, 198, 232),
            v.land(196, 186, 224),
            v.land(250, 248, 255),
        )
    };
    let r = v.rect;
    let line = |x: f32| soil(x, v.floor + 2.0);
    let back = |x: f32| soil(x * 1.35 + 700.0, v.floor - 8.0) - 6.0;
    ground(p, r, back, veil(blend(top, foot, 0.5), 0.7), veil(foot, 0.7));
    ground(p, r, line, top, foot);
    let mut m = Mesh::default();
    for i in 0..(r.width() / 74.0) as u32 {
        if pick(i, 31) < 0.25 {
            continue;
        }
        let x = r.left() + (i as f32 + pick(i, 32)) * 74.0;
        let w = 7.0 + 19.0 * pick(i, 33).powi(2);
        let y = line(x) + 7.0 + w * 0.3 + 10.0 * pick(i, 34);
        let c = pos2(x, y);
        puff(
            &mut m,
            c + vec2(-1.2, 1.4),
            vec2(w * 1.14, w * 0.36),
            0.8,
            veil(rim, 0.5),
        );
        puff(&mut m, c, vec2(w, w * 0.29), 0.84, veil(dip, 0.95));
    }
    p.add(Shape::mesh(m));
}

pub fn paint(p: &Painter, v: &View) {
    let r = v.rect;
    let sky = v.floor - r.top();
    stars(p, r, sky, v.time, v.dark);
    let d = Disc {
        c: pos2(r.left() + r.width() * 0.66, r.top() + sky * 0.37),
        r: (r.width() * 0.33).min(sky * 0.62),
        turn: v.time * 0.011,
    };
    galaxy(p, &d, v.dark, v.bright(1.15, 0.85));
    let mut m = Mesh::default();
    if v.dark {
        falling_star(&mut m, r, sky, v.time, 23.0);
    }
    p.add(Shape::mesh(m));
    if !v.has_land() {
        return;
    }
    let size = (sky * 0.085).clamp(30.0, 76.0);
    let c = pos2(r.left() + r.width() * 0.15, r.top() + sky * 0.64);
    planet(
        p,
        c,
        size,
        v.time,
        v.dark,
        v.bright(0.94, if v.dark { 0.62 } else { 0.8 }),
    );
    moon(p, v);
}

pub fn preview(p: &Painter, r: Rect, dark: bool) {
    stars(p, r, r.height(), 3.0, dark);
    let d = Disc {
        c: pos2(r.left() + r.width() * 0.66, r.center().y),
        r: r.width() * 0.36,
        turn: 0.9,
    };
    galaxy(p, &d, dark, 1.1);
    let c = pos2(r.left() + r.width() * 0.2, r.top() + r.height() * 0.62);
    planet(p, c, r.height() * 0.13, 0.0, dark, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arms_start_at_the_core_and_stay_on_the_disc() {
        let d = Disc {
            c: pos2(0.0, 0.0),
            r: 100.0,
            turn: 3.0,
        };
        for i in 0..2000 {
            let (far, a) = on_arm(i);
            assert!((0.06..=1.0).contains(&far) && a.is_finite());
            assert!(d.at(far, a).to_vec2().length() <= 100.5);
        }
    }

    #[test]
    fn shapes_are_valid_and_the_moon_line_is_gentle() {
        let mut m = Mesh::default();
        let c = pos2(50.0, 50.0);
        ring(&mut m, c, 20.0, true, [Color32::WHITE; 3]);
        globe(
            &mut m,
            c,
            20.0,
            9.0,
            Color32::WHITE,
            Color32::RED,
            Color32::BLACK,
            1.0,
        );
        assert!(m.is_valid() && m.vertices.iter().all(|v| v.pos.is_finite()));
        for x in 0..4000 {
            let (a, b) = (soil(x as f32, 700.0), soil(x as f32 + 1.0, 700.0));
            assert!((640.0..700.0).contains(&a) && (a - b).abs() < 0.6);
        }
    }
}
