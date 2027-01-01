//! Rust, scene/sea.rs, "Deniz altı" manzarası — yukarıdan süzülen ışık, yükselen kabarcıklar, geçen balık sürüleri,
//! nabız gibi atan denizanaları, dipte sallanan yosunlar

use super::{dir, ground, light, pick, puff, ribbon, ridge, smooth, soft_dot, veil, View};
use crate::theme::mix;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};
use std::f32::consts::{PI, TAU};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Yüzeyden inen ışık demetleri
fn shafts(p: &Painter, r: Rect, sky: f32, time: f32, dark: bool) {
    let mut m = Mesh::default();
    for i in 0..8 {
        let u = (i as f32 + 0.5) / 8.0 + 0.05 * (time * 0.05 * (1.0 + pick(i, 1)) + i as f32).sin();
        let power = 0.45
            + 0.55
                * (time * (0.10 + 0.12 * pick(i, 2)) + pick(i, 3) * TAU)
                    .sin()
                    .powi(2);
        let x = r.left() + u * r.width();
        let (w0, w1) = (26.0 + 46.0 * pick(i, 4), 120.0 + 150.0 * pick(i, 5));
        let deep = sky * (0.62 + 0.34 * pick(i, 6));
        let slant = (u - 0.35) * 0.5 * deep;
        let c = if dark {
            light(rgb(92, 214, 255), 0.115 * power)
        } else {
            veil(Color32::WHITE, 0.34 * power)
        };
        let n = m.vertices.len() as u32;
        const ROWS: u32 = 5;
        for k in 0..=ROWS {
            let t = k as f32 / ROWS as f32;
            let y = r.top() - 4.0 + deep * t;
            let (mid, half) = (x + slant * t, (w0 + (w1 - w0) * t) * 0.5);
            m.colored_vertex(pos2(mid - half, y), Color32::TRANSPARENT);
            m.colored_vertex(pos2(mid, y), c.gamma_multiply((1.0 - t).powf(1.2)));
            m.colored_vertex(pos2(mid + half, y), Color32::TRANSPARENT);
            if k > 0 {
                let b = n + k * 3;
                for q in 0..2 {
                    m.add_triangle(b - 3 + q, b + q, b - 2 + q);
                    m.add_triangle(b + q, b + 1 + q, b - 2 + q);
                }
            }
        }
    }
    p.add(Shape::mesh(m));
}

/// İçi boş yuvarlak: kabarcığın zarı
fn hoop(m: &mut Mesh, c: Pos2, r: f32, w: f32, color: Color32) {
    const SIDES: u32 = 16;
    let n = m.vertices.len() as u32;
    for k in 0..SIDES {
        let d = dir(k as f32 / SIDES as f32 * TAU);
        m.colored_vertex(c + d * (r - w), Color32::TRANSPARENT);
        m.colored_vertex(c + d * r, color);
        m.colored_vertex(c + d * (r + 0.8), Color32::TRANSPARENT);
        let (a, b) = (n + k * 3, n + (k + 1) % SIDES * 3);
        for q in 0..2 {
            m.add_triangle(a + q, b + q, a + 1 + q);
            m.add_triangle(b + q, b + 1 + q, a + 1 + q);
        }
    }
}

/// Kabarcığın yeri ve yarıçapı: dipten çıkar, yükseldikçe büyür
fn bubble(i: u32, r: Rect, sky: f32, time: f32) -> (Pos2, f32) {
    const SOURCES: u32 = 6;
    let src = i % SOURCES;
    let near = pick(i, 11);
    let h = sky + 60.0;
    let up = (pick(i, 12) * h + time * (22.0 + 34.0 * near)).rem_euclid(h);
    let x = r.left() + (src as f32 + 0.15 + 0.7 * pick(src, 13)) / SOURCES as f32 * r.width();
    let sway = (up * 0.021 + pick(i, 14) * TAU).sin() * (4.0 + 10.0 * up / h) + (pick(i, 15) - 0.5) * 26.0;
    let size = (1.6 + 5.2 * near * near) * (0.6 + 0.6 * up / h);
    (pos2(x + sway, r.top() + sky + 16.0 - up), size)
}

fn bubbles(p: &Painter, r: Rect, sky: f32, time: f32, dark: bool) {
    let mut m = Mesh::default();
    let n = (r.area() / 17_000.0).clamp(10.0, 72.0) as u32;
    for i in 0..n {
        let (c, size) = bubble(i, r, sky, time);
        // yüzeye yaklaşırken ve dipten çıkarken soluk
        let t = (c.y - r.top()) / sky;
        let a = smooth(t * 6.0) * smooth((1.06 - t) * 5.0);
        let edge = if dark {
            light(rgb(168, 236, 255), 0.5 * a)
        } else {
            veil(rgb(255, 255, 255), 0.9 * a)
        };
        hoop(&mut m, c, size, size * 0.5, edge);
        let shine = c + vec2(-0.36, -0.4) * size;
        soft_dot(
            &mut m,
            shine,
            (size * 0.34).max(0.9),
            if dark {
                light(Color32::WHITE, 0.75 * a)
            } else {
                veil(Color32::WHITE, a)
            },
        );
    }
    p.add(Shape::mesh(m));
}

/// `way`: 1 sağa, -1 sola yüzer
fn fish(m: &mut Mesh, c: Pos2, len: f32, way: f32, tilt: f32, flap: f32, body: Color32, belly: Color32) {
    let (s, co) = tilt.sin_cos();
    let at = |x: f32, y: f32| c + vec2(way * (x * co - y * s), x * s + y * co) * len;
    let n = m.vertices.len() as u32;
    // gövde: burundan kuyruğa ince mercek
    const PTS: [(f32, f32); 7] = [
        (0.50, 0.0),
        (0.36, 0.11),
        (0.14, 0.17),
        (-0.10, 0.145),
        (-0.28, 0.07),
        (-0.36, 0.035),
        (-0.40, 0.03),
    ];
    for (x, y) in PTS {
        let bend = flap * (0.5 - x).powi(2) * 0.12;
        m.colored_vertex(at(x, bend - y), body);
        m.colored_vertex(at(x, bend + y * 0.9), belly);
    }
    for k in 1..PTS.len() as u32 {
        let b = n + k * 2;
        m.add_triangle(b - 2, b, b - 1);
        m.add_triangle(b - 1, b, b + 1);
    }
    let bend = flap * 0.10;
    let t = m.vertices.len() as u32;
    for (x, y) in [(-0.36, 0.0), (-0.62, -0.17), (-0.54, 0.0), (-0.62, 0.17)] {
        m.colored_vertex(at(x, y + bend * (1.0 + (-0.36 - x) * 2.0)), body);
    }
    m.add_triangle(t, t + 1, t + 2);
    m.add_triangle(t, t + 2, t + 3);
    // sırt yüzgeci
    super::triangle(m, at(0.16, -0.15), at(-0.12, -0.13), at(-0.10, -0.25), body);
}

struct School {
    count: u32,
    len: f32,
    speed: f32,
    way: f32,
    /// yüzdüğü yükseklik (0 tepe, 1 dip)
    high: f32,
    spread: Vec2,
    body: Color32,
    belly: Color32,
    salt: u32,
}

fn school(p: &Painter, r: Rect, sky: f32, time: f32, s: &School) {
    let mut m = Mesh::default();
    let track = r.width() + s.spread.x * 2.0 + 500.0;
    let gone = (time * s.speed + pick(s.salt, 1) * track).rem_euclid(track) - s.spread.x - 250.0;
    let head = if s.way > 0.0 {
        r.left() + gone
    } else {
        r.right() - gone
    };
    let path = |x: f32| (x * 0.0042 + s.salt as f32).sin() * 26.0;
    for i in 0..s.count {
        let q = s.salt + 10;
        let mine = vec2(pick(i, q) - 0.5, (pick(i, q + 1) + pick(i, q + 2)) * 0.5 - 0.5);
        let drift = vec2(
            (time * 0.33 + pick(i, q + 3) * TAU).sin() * 9.0,
            (time * 0.5 + pick(i, q + 4) * TAU).sin() * 5.0,
        );
        let x = head + mine.x * s.spread.x * 2.0 + drift.x;
        let y = r.top() + sky * s.high + path(x) + mine.y * s.spread.y * 2.0 + drift.y;
        let tilt = (path(x + 8.0) - path(x - 8.0)) / 16.0 * s.way;
        let flap = (time * (5.0 + 3.0 * pick(i, q + 5)) + pick(i, q + 6) * TAU).sin();
        let len = s.len * (0.75 + 0.5 * pick(i, q + 7));
        fish(&mut m, pos2(x, y), len, s.way, tilt, flap, s.body, s.belly);
    }
    p.add(Shape::mesh(m));
}

/// Nabız: kasılma hızlı, açılma yavaş; -1..1
fn pulse(t: f32) -> f32 {
    let k = t.rem_euclid(1.0);
    if k < 0.3 {
        (k / 0.3 * PI).cos()
    } else {
        -((k - 0.3) / 0.7 * PI).cos()
    }
}

fn jelly(p: &Painter, c: Pos2, r: f32, time: f32, tint: Color32, dark: bool, a: f32) {
    // açık denizde ışık değil renk: daha dolgun boyanır
    let ink = |c: Color32, a: f32| {
        if dark {
            light(c, a)
        } else {
            veil(c, (a * 2.5).min(0.9))
        }
    };
    let beat = pulse(time * 0.28);
    let (w, h) = (r * (1.0 - 0.10 * beat), r * (0.84 + 0.12 * beat));
    let mut m = Mesh::default();
    puff(&mut m, c, vec2(r, r) * 2.3, 0.04, ink(tint, 0.13 * a));
    // dokunaçlar: çanın hareketini gecikerek izler
    let pale = mix(tint, Color32::WHITE, 0.35);
    for k in 0..9u32 {
        let u = k as f32 / 8.0 * 2.0 - 1.0;
        let long = r * (1.5 + 1.1 * pick(k, 51)) * (1.0 - 0.25 * u.abs());
        let pts: Vec<Pos2> = (0..9)
            .map(|j| {
                let t = j as f32 / 8.0;
                let late = (time * 1.5 - t * 3.6 + k as f32 * 0.7).sin();
                let x = u * w * 0.86 * (1.0 - 0.18 * t) + late * r * 0.16 * t;
                c + vec2(x, h * 0.08 + long * t * (1.0 - 0.05 * beat))
            })
            .collect();
        ribbon(
            &mut m,
            &pts,
            (r * 0.045, r * 0.012),
            ink(pale, 0.5 * a),
            ink(tint, 0.0),
        );
    }
    for k in 0..3u32 {
        let u = k as f32 - 1.0;
        let pts: Vec<Pos2> = (0..8)
            .map(|j| {
                let t = j as f32 / 7.0;
                let late = (time * 1.2 - t * 4.4 + k as f32 * 2.0).sin();
                c + vec2(u * w * 0.22 + late * r * 0.13 * t, r * 1.35 * t)
            })
            .collect();
        ribbon(
            &mut m,
            &pts,
            (r * 0.20, r * 0.05),
            ink(pale, 0.34 * a),
            ink(tint, 0.0),
        );
    }
    // çan: ortası saydam, kenarı parlak
    const SIDES: u32 = 22;
    let n = m.vertices.len() as u32;
    m.colored_vertex(c - vec2(0.0, h * 0.42), ink(tint, 0.20 * a));
    for k in 0..=SIDES {
        let d = PI + k as f32 / SIDES as f32 * PI;
        let (x, y) = (d.cos(), d.sin());
        // etek dalgalı
        let hem = if y > -0.12 {
            (time * 2.0 + x * 9.0).sin() * 0.02 * r
        } else {
            0.0
        };
        let at = |f: f32| c + vec2(x * w * f, y * h * f + hem);
        m.colored_vertex(at(0.78), ink(tint, 0.30 * a));
        m.colored_vertex(at(0.97), ink(pale, 0.62 * a));
        m.colored_vertex(at(1.0) + vec2(x, y) * 1.3, Color32::TRANSPARENT);
        if k > 0 {
            let b = n + 1 + k * 3;
            m.add_triangle(n, b - 3, b);
            for q in 0..2 {
                m.add_triangle(b - 3 + q, b + q, b - 2 + q);
                m.add_triangle(b + q, b + 1 + q, b - 2 + q);
            }
        }
    }
    // altı boş kalmasın
    m.add_triangle(n, n + 1, n + 1 + SIDES * 3);
    // eteğin alt çizgisi
    let hem: Vec<Pos2> = (0..=12)
        .map(|k| {
            let x = k as f32 / 6.0 - 1.0;
            let y = h * 0.10 * (1.0 - x * x) + (time * 2.0 + x * 9.0).sin() * 0.03 * r;
            c + vec2(x * w * 0.97, y)
        })
        .collect();
    ribbon(
        &mut m,
        &hem,
        (r * 0.06, r * 0.06),
        ink(pale, 0.5 * a),
        ink(pale, 0.5 * a),
    );
    for k in 0..5u32 {
        let d = PI * (1.18 + 0.16 * k as f32);
        let at = c + vec2(d.cos() * w * 0.5, d.sin() * h * 0.56);
        puff(
            &mut m,
            at,
            vec2(r * 0.10, r * 0.07),
            0.3,
            ink(Color32::WHITE, 0.22 * a),
        );
    }
    p.add(Shape::mesh(m));
}

fn weed(m: &mut Mesh, foot: Pos2, h: f32, i: u32, time: f32, root: Color32, tip: Color32) {
    const N: usize = 11;
    let at = |t: f32| {
        let bend = (time * 0.55 - t * 2.4 + pick(i, 61) * TAU).sin() * 0.16 * t
            + 0.10 * (time * 0.17 + foot.x * 0.01).sin() * t;
        foot + vec2(
            h * (bend + 0.04 * (t * 9.0 + pick(i, 62) * 6.0).sin() * t),
            -h * t,
        )
    };
    let pts: Vec<Pos2> = (0..N).map(|k| at(k as f32 / (N - 1) as f32)).collect();
    ribbon(m, &pts, (h * 0.034 + 1.6, 0.8), root, tip);
    for k in 2..N {
        let t = k as f32 / (N - 1) as f32;
        let way = (pts[k] - pts[k - 1]).normalized();
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let out = (vec2(-way.y, way.x) * side + way * 0.9).normalized();
        let long = h * 0.15 * (1.15 - 0.6 * t);
        let c = super::blend(root, tip, t);
        let bow = vec2(way.x, way.y) * long * 0.3;
        ribbon(
            m,
            &[pts[k], pts[k] + out * long * 0.55, pts[k] + out * long + bow],
            (h * 0.030 + 1.0, 0.4),
            c,
            c,
        );
    }
}

/// Dallanan mercan
fn coral(m: &mut Mesh, foot: Pos2, h: f32, a: f32, deep: u32, seed: u32, c: Color32) {
    let tip = foot + dir(a) * h;
    ribbon(m, &[foot, tip], (h * 0.24 + 1.0, h * 0.17 + 1.0), c, c);
    soft_dot(m, tip, h * 0.15 + 1.2, c);
    if deep == 0 {
        return;
    }
    for k in 0..2u32 {
        let turn = (k as f32 - 0.5) * (0.8 + 0.5 * pick(seed, 71 + k));
        coral(
            m,
            tip,
            h * (0.66 + 0.16 * pick(seed, 73 + k)),
            a + turn,
            deep - 1,
            seed * 2 + k + 1,
            c,
        );
    }
}

/// Denizanası: ağır ağır yükselir, tepeden çıkınca dipten yeniden gelir
fn drifting(p: &Painter, v: &View, sky: f32) {
    let r = v.rect;
    for (i, tint) in [rgb(255, 128, 214), rgb(122, 170, 255), rgb(150, 255, 226)]
        .into_iter()
        .enumerate()
    {
        let i = i as u32;
        let size = (sky * (0.036 + 0.026 * pick(i, 41))).clamp(14.0, 52.0);
        let h = sky + size * 9.0;
        let beat = pulse(v.time * 0.28);
        let up = (v.time * (5.5 + 3.0 * pick(i, 42)) + pick(i, 43) * h).rem_euclid(h) + beat * 2.0;
        let x = [0.24, 0.80, 0.55][i as usize] * r.width() + (v.time * 0.06 + i as f32 * 2.0).sin() * 46.0;
        let c = pos2(r.left() + x, r.top() + sky + size * 2.0 - up);
        let t = (c.y - r.top()) / sky;
        let a = smooth((1.0 - t) * 4.0) * smooth((t + 0.1) * 5.0);
        let tint = if v.dark {
            tint
        } else {
            mix(tint, rgb(226, 84, 170), 0.45)
        };
        jelly(
            p,
            c,
            size,
            v.time + i as f32 * 1.3,
            tint,
            v.dark,
            a * if v.dark { 0.8 } else { 0.95 },
        );
    }
}

pub fn paint(p: &Painter, v: &View) {
    let r = v.rect;
    let sky = v.floor - r.top();
    shafts(p, r, sky, v.time, v.dark);
    if !v.has_land() {
        bubbles(p, r, sky, v.time, v.dark);
        return;
    }
    let (far, mid, gold) = if v.dark {
        (rgb(64, 138, 164), rgb(92, 176, 196), rgb(255, 178, 96))
    } else {
        (rgb(112, 182, 208), rgb(72, 156, 190), rgb(255, 150, 70))
    };
    let schools = [
        School {
            count: 30,
            len: 11.0,
            speed: 15.0,
            way: 1.0,
            high: 0.36,
            spread: vec2(130.0, 42.0),
            body: veil(far, 0.42),
            belly: veil(mix(far, Color32::WHITE, 0.3), 0.42),
            salt: 100,
        },
        School {
            count: 16,
            len: 19.0,
            speed: 21.0,
            way: -1.0,
            high: 0.62,
            spread: vec2(150.0, 46.0),
            body: veil(mid, 0.55),
            belly: veil(mix(mid, Color32::WHITE, 0.35), 0.55),
            salt: 200,
        },
    ];
    for s in &schools {
        school(p, r, sky, v.time, s);
    }
    drifting(p, v, sky);
    let (back, sand, deep, root, tip, reef) = if v.dark {
        (
            v.land(14, 62, 78),
            v.land(44, 92, 98),
            v.land(14, 44, 54),
            v.land(8, 60, 56),
            v.land(44, 146, 110),
            [v.land(176, 74, 106), v.land(206, 120, 70), v.land(122, 84, 170)],
        )
    } else {
        (
            v.land(150, 212, 224),
            v.land(250, 234, 200),
            v.land(232, 212, 172),
            v.land(70, 168, 140),
            v.land(140, 214, 160),
            [
                v.land(250, 140, 160),
                v.land(255, 176, 120),
                v.land(190, 150, 232),
            ],
        )
    };
    let far_line = |x: f32| ridge(x, v.floor, 74.0, 3.1);
    ground(p, r, far_line, veil(back, 0.6), veil(back, 0.35));
    let mut m = Mesh::default();
    let n = (r.width() / 30.0) as u32;
    let line = |x: f32| ridge(x, v.floor + 10.0, 34.0, 1.7);
    for i in 0..n {
        // öbek öbek
        if pick(i / 4, 81) < 0.45 || pick(i, 82) < 0.25 {
            continue;
        }
        let x = r.left() + (i as f32 + pick(i, 83)) * 30.0;
        let h = 52.0 + 120.0 * pick(i, 84).powi(2);
        weed(
            &mut m,
            pos2(x, line(x) + 8.0),
            h,
            i,
            v.time,
            veil(root, 0.92),
            veil(tip, 0.92),
        );
    }
    for i in 0..(r.width() / 150.0) as u32 {
        if pick(i, 85) < 0.3 {
            continue;
        }
        let x = r.left() + (i as f32 + 0.15 + 0.7 * pick(i, 86)) * 150.0;
        let c = reef[(pick(i, 87) * 3.0) as usize % 3];
        let foot = pos2(x, line(x) + 6.0);
        let h = 9.0 + 7.0 * pick(i, 88);
        coral(&mut m, foot, h, -PI / 2.0 - 0.35, 3, i * 7 + 1, c);
        coral(&mut m, foot, h * 0.85, -PI / 2.0 + 0.4, 3, i * 7 + 3, c);
    }
    p.add(Shape::mesh(m));
    ground(p, r, line, sand, deep);
    // birkaç turuncu balık önde
    let near = School {
        count: 6,
        len: 24.0,
        speed: 17.0,
        way: 1.0,
        high: 0.80,
        spread: vec2(110.0, 28.0),
        body: veil(gold, if v.dark { 0.72 } else { 0.9 }),
        belly: veil(mix(gold, Color32::WHITE, 0.45), if v.dark { 0.72 } else { 0.9 }),
        salt: 300,
    };
    school(p, r, sky, v.time, &near);
    bubbles(p, r, sky, v.time, v.dark);
}

pub fn preview(p: &Painter, r: Rect, dark: bool) {
    shafts(p, r, r.height() * 1.3, 4.0, dark);
    let c = pos2(r.left() + r.width() * 0.72, r.top() + r.height() * 0.36);
    jelly(p, c, r.height() * 0.15, 1.1, rgb(255, 128, 214), dark, 1.0);
    let mut m = Mesh::default();
    let body = if dark {
        rgb(255, 178, 96)
    } else {
        rgb(255, 150, 70)
    };
    for (i, (x, y)) in [(0.2, 0.34), (0.34, 0.5), (0.16, 0.62)].into_iter().enumerate() {
        let at = r.min + vec2(x, y) * r.size();
        fish(
            &mut m,
            at,
            11.0,
            1.0,
            0.0,
            i as f32 - 1.0,
            body,
            mix(body, Color32::WHITE, 0.4),
        );
    }
    for i in 0..7 {
        let at = r.min + vec2(pick(i, 30), pick(i, 31)) * r.size();
        let c = if dark {
            light(rgb(168, 236, 255), 0.6)
        } else {
            veil(Color32::WHITE, 0.95)
        };
        hoop(&mut m, at, 1.6 + 1.8 * pick(i, 32), 1.2, c);
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubbles_rise_and_pulse_is_smooth() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
        for i in 0..70 {
            let ((a, sa), (b, sb)) = (bubble(i, r, 720.0, 50.0), bubble(i, r, 720.0, 50.033));
            assert!(sa > 0.5 && sa < 9.0 && (sa - sb).abs() < 0.2 || (a.y - b.y).abs() > 500.0);
            assert!(b.y < a.y || b.y - a.y > 500.0, "{i}");
            assert!((-60.0..1340.0).contains(&a.x));
        }
        for k in 0..1000 {
            let t = k as f32 * 0.01;
            assert!(pulse(t).abs() <= 1.0 && (pulse(t) - pulse(t + 0.005)).abs() < 0.06);
        }
    }

    #[test]
    fn creatures_are_closed_shapes() {
        let mut m = Mesh::default();
        for k in 0..20 {
            fish(
                &mut m,
                pos2(50.0, 50.0),
                20.0,
                if k % 2 == 0 { 1.0 } else { -1.0 },
                0.1,
                k as f32 * 0.1 - 1.0,
                Color32::RED,
                Color32::WHITE,
            );
        }
        weed(
            &mut m,
            pos2(50.0, 60.0),
            40.0,
            3,
            8.0,
            Color32::GREEN,
            Color32::WHITE,
        );
        coral(&mut m, pos2(50.0, 60.0), 8.0, -1.5, 3, 5, Color32::RED);
        hoop(&mut m, pos2(50.0, 50.0), 4.0, 2.0, Color32::WHITE);
        assert!(m.is_valid() && m.vertices.iter().all(|v| v.pos.is_finite()));
    }
}
