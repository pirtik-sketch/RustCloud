//! Rust, scene/meadow.rs, "Ateş böcekleri" manzarası — ay ışığında sallanan otlar, yanıp sönen ateş böcekleri, yerde
//! gezinen sis. Gündüz temalarında böceklerin yerini ışıkta süzülen tohumlar alır.

use super::{dir, ground, light, pick, puff, ribbon, ridge, smooth, soft_dot, veil, View};
use crate::theme::mix;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape};
use std::f32::consts::{PI, TAU};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Böceğin yeri (0..1 alan içinde) ve o anki parlaklığı
fn bug(i: u32, time: f32) -> (f32, f32, f32) {
    let s =
        |salt: u32, speed: f32| (time * speed * (0.6 + 0.8 * pick(i, salt)) + pick(i, salt + 1) * TAU).sin();
    let x = pick(i, 11) + 0.045 * s(12, 0.21) + 0.018 * s(14, 0.62);
    let y = 0.30 + 0.66 * pick(i, 16).powf(0.7) + 0.06 * s(17, 0.17) + 0.02 * s(19, 0.55);
    // yanıp sönüş: uzun karanlık, yumuşak bir parlama
    let t = (time * (0.16 + 0.12 * pick(i, 21)) + pick(i, 22)).fract();
    let on = if t < 0.5 {
        (t / 0.5 * PI).sin().powi(2)
    } else {
        0.0
    };
    (x.rem_euclid(1.0), y.clamp(0.0, 1.0), on)
}

fn bugs(p: &Painter, r: Rect, sky: f32, time: f32, dark: bool, n: u32) {
    let mut m = Mesh::default();
    for i in 0..n {
        let (x, y, on) = bug(i, time);
        let at = pos2(r.left() + x * r.width(), r.top() + y * sky);
        let near = 0.6 + 0.7 * pick(i, 23);
        if dark {
            if on < 0.01 {
                continue;
            }
            let warm = mix(rgb(255, 214, 92), rgb(190, 255, 120), pick(i, 24) * 0.7);
            puff(
                &mut m,
                at,
                vec2(30.0, 30.0) * near * (0.7 + 0.3 * on),
                0.02,
                light(warm, 0.20 * on),
            );
            soft_dot(&mut m, at, 7.0 * near, light(warm, 0.55 * on));
            soft_dot(&mut m, at, 2.6 * near, light(rgb(255, 252, 224), on));
        } else {
            let a = 0.4 + 0.35 * pick(i, 24);
            soft_dot(&mut m, at, 9.0 * near, veil(rgb(250, 190, 60), a * 0.5));
            soft_dot(&mut m, at, 2.6 * near, veil(rgb(255, 255, 255), a + 0.25));
        }
    }
    p.add(Shape::mesh(m));
}

/// Otların üstünden geçen rüzgâr: -1..1
fn wind(x: f32, time: f32) -> f32 {
    0.55 * (x * 0.006 - time * 0.7).sin() + 0.3 * (x * 0.021 - time * 1.3).sin() + 0.15 * (time * 0.31).sin()
}

struct Grass {
    step: f32,
    tall: (f32, f32),
    base: f32,
    root: Color32,
    tip: Color32,
    /// her kaç ottan biri başaklı
    seeds: f32,
    salt: u32,
}

fn grass(p: &Painter, r: Rect, time: f32, g: &Grass) {
    let mut m = Mesh::default();
    let n = (r.width() / g.step).ceil() as u32 + 1;
    for i in 0..n {
        let s = g.salt;
        let x = r.left() + (i as f32 + pick(i, s) - 0.5) * g.step;
        let h = g.tall.0 + (g.tall.1 - g.tall.0) * pick(i, s + 1).powi(2);
        let lean = (pick(i, s + 2) - 0.5) * 0.5 + 0.34 * wind(x, time + pick(i, s + 3));
        let foot = pos2(x, g.base + 4.0);
        let at = |t: f32| foot + vec2(lean * h * t * t, -h * t * (1.0 - 0.18 * lean.abs() * t));
        let pts = [at(0.0), at(0.38), at(0.72), at(1.0)];
        ribbon(&mut m, &pts, (2.6, 0.3), g.root, g.tip);
        if pick(i, s + 4) < g.seeds {
            let top = pts[3];
            let way = (pts[3] - pts[2]).normalized();
            for k in 0..6 {
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let c = top - way * (k as f32 * 2.7) + vec2(way.y, -way.x) * side * 1.7;
                puff(&mut m, c, vec2(1.7, 2.3), 0.6, g.tip);
            }
        }
    }
    p.add(Shape::mesh(m));
}

fn tree(m: &mut Mesh, foot: Pos2, h: f32, i: u32, c: Color32) {
    ribbon(m, &[foot, foot - vec2(0.0, h * 0.5)], (h * 0.09, h * 0.05), c, c);
    for k in 0..6u32 {
        let a = TAU * (k as f32 + pick(i, 41 + k)) / 6.0;
        let at = foot + vec2(a.cos() * h * 0.20, -h * 0.66 + a.sin() * h * 0.15);
        let r = h * (0.19 + 0.07 * pick(i, 50 + k));
        puff(m, at, vec2(r * 1.1, r), 0.86, c);
    }
}

fn moon(p: &Painter, c: Pos2, r: f32, dark: bool, power: f32) {
    let mut m = Mesh::default();
    if dark {
        for (k, a) in [(6.5, 0.07), (3.2, 0.10), (1.7, 0.16)] {
            puff(&mut m, c, vec2(r, r) * k, 0.06, light(rgb(178, 206, 255), a));
        }
        puff(&mut m, c, vec2(r, r), 0.95, veil(rgb(232, 238, 246), power));
        for (x, y, s) in [
            (-0.32, -0.2, 0.25),
            (0.28, 0.18, 0.32),
            (-0.1, 0.46, 0.17),
            (0.34, -0.38, 0.14),
        ] {
            puff(
                &mut m,
                c + vec2(x, y) * r,
                vec2(s, s) * r,
                0.5,
                veil(rgb(140, 158, 188), 0.55 * power),
            );
        }
    } else {
        for (k, a) in [(7.0, 0.20), (3.4, 0.28), (1.0, 0.8)] {
            puff(&mut m, c, vec2(r, r) * k, 0.12, veil(rgb(255, 226, 150), a));
        }
    }
    p.add(Shape::mesh(m));
}

pub fn paint(p: &Painter, v: &View) {
    let r = v.rect;
    let sky = v.floor - r.top();
    let n = (r.area() / 15_000.0).clamp(8.0, 84.0) as u32;
    if !v.has_land() {
        bugs(p, r, sky, v.time, v.dark, n);
        return;
    }
    if v.dark {
        let mut m = Mesh::default();
        for i in 0..(r.width() / 16.0) as u32 {
            let at = pos2(
                r.left() + pick(i, 1) * r.width(),
                r.top() + pick(i, 2).powf(1.4) * sky * 0.7,
            );
            let blink = 0.7 + 0.3 * (v.time * (0.5 + pick(i, 3)) + pick(i, 4) * TAU).sin();
            soft_dot(
                &mut m,
                at,
                1.3 + 0.9 * pick(i, 5),
                light(rgb(220, 232, 255), blink * 0.55),
            );
        }
        p.add(Shape::mesh(m));
    }
    let size = (sky * 0.045).clamp(18.0, 36.0);
    moon(
        p,
        pos2(r.left() + r.width() * 0.79, r.top() + sky * 0.2),
        size,
        v.dark,
        v.bright(0.95, 0.66),
    );
    let (far, near, leaf) = if v.dark {
        (v.land(24, 54, 60), v.land(12, 34, 34), v.land(10, 30, 32))
    } else {
        (
            v.land(196, 224, 186),
            v.land(168, 206, 150),
            v.land(140, 186, 128),
        )
    };
    let back = |x: f32| ridge(x, v.floor - 10.0, 92.0, 1.4);
    ground(p, r, back, veil(far, 0.72), veil(far, 0.5));
    let mut m = Mesh::default();
    for i in 0..(r.width() / 46.0) as u32 {
        if pick(i / 4, 61) < 0.42 || pick(i, 62) < 0.15 {
            continue;
        }
        let x = r.left() + (i as f32 + pick(i, 63)) * 46.0;
        tree(
            &mut m,
            pos2(x, back(x) + 5.0),
            36.0 + 34.0 * pick(i, 64),
            i,
            veil(leaf, 0.88),
        );
    }
    // yerde gezinen sis
    let fog = if v.dark {
        veil(rgb(150, 196, 206), 0.075)
    } else {
        veil(Color32::WHITE, 0.30)
    };
    for i in 0..7 {
        let w = r.width() + 700.0;
        let x = (pick(i, 71) * w + v.time * (3.0 + 5.0 * pick(i, 72))).rem_euclid(w) - 350.0;
        let y = v.floor - 20.0 - 62.0 * pick(i, 73);
        let size = vec2(210.0 + 130.0 * pick(i, 74), 20.0 + 16.0 * pick(i, 75));
        puff(&mut m, pos2(r.left() + x, y), size, 0.1, fog);
    }
    p.add(Shape::mesh(m));
    let front = |x: f32| ridge(x, v.floor + 8.0, 34.0, 4.8);
    ground(p, r, front, near, near);
    bugs(p, r, sky, v.time, v.dark, n);
    let (r1, t1, r2, t2) = if v.dark {
        (
            v.land(12, 38, 34),
            v.land(46, 92, 72),
            v.land(5, 20, 20),
            v.land(20, 56, 46),
        )
    } else {
        (
            v.land(150, 196, 120),
            v.land(206, 226, 150),
            v.land(118, 172, 98),
            v.land(172, 208, 126),
        )
    };
    let low = Grass {
        step: 6.5,
        tall: (34.0, 92.0),
        base: v.floor - 2.0,
        root: r1,
        tip: t1,
        seeds: 0.10,
        salt: 81,
    };
    grass(p, r, v.time, &low);
    let high = Grass {
        step: 5.0,
        tall: (20.0, 66.0),
        base: v.floor + 6.0,
        root: r2,
        tip: t2,
        seeds: 0.05,
        salt: 91,
    };
    grass(p, r, v.time, &high);
}

pub fn preview(p: &Painter, r: Rect, dark: bool) {
    moon(
        p,
        pos2(r.left() + r.width() * 0.78, r.top() + r.height() * 0.3),
        7.0,
        dark,
        0.95,
    );
    let mut m = Mesh::default();
    for i in 0..9u32 {
        let at = r.min + vec2(pick(i, 30) * r.width(), (0.15 + 0.6 * pick(i, 31)) * r.height());
        let a = 0.5 + 0.5 * smooth(pick(i, 32));
        if dark {
            soft_dot(&mut m, at, 9.0, light(rgb(255, 214, 92), 0.34 * a));
            soft_dot(&mut m, at, 2.2, light(rgb(255, 250, 220), a));
        } else {
            soft_dot(&mut m, at, 4.0, veil(rgb(255, 200, 90), 0.5 * a));
        }
    }
    let c = if dark { rgb(30, 78, 62) } else { rgb(150, 196, 120) };
    for i in 0..(r.width() / 3.4) as u32 {
        let foot = pos2(r.left() + i as f32 * 3.4, r.bottom() + 1.0);
        let h = 7.0 + 11.0 * pick(i, 33);
        let tip = foot + dir(-PI / 2.0 + (pick(i, 34) - 0.4) * 0.5) * h;
        ribbon(&mut m, &[foot, tip], (1.8, 0.3), c, c);
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bugs_stay_low_and_glow_softly() {
        for i in 0..80 {
            let mut lit = 0;
            for k in 0..600 {
                let (x, y, on) = bug(i, k as f32 * 0.1);
                assert!((0.0..=1.0).contains(&x) && (0.15..=1.0).contains(&y) && (0.0..=1.0).contains(&on));
                let next = bug(i, k as f32 * 0.1 + 0.033);
                assert!((next.2 - on).abs() < 0.09, "{i} {k}");
                lit += (on > 0.3) as u32;
            }
            // hep yanık ya da hep sönük kalmaz
            assert!((90..420).contains(&lit), "{i}: {lit}");
        }
    }

    #[test]
    fn wind_is_gentle() {
        for k in 0..2000 {
            let (x, t) = (k as f32 * 3.1, k as f32 * 0.7);
            assert!(wind(x, t).abs() <= 1.0);
            assert!((wind(x, t) - wind(x, t + 0.033)).abs() < 0.04);
        }
    }
}
