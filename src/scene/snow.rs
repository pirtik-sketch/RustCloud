//! Rust, scene/snow.rs, "Kar" manzarası — yağan kar, altta karlı tepeler ve çamlar

use super::{dir, ground, pick, pine, ridge, soft_dot, View};
use crate::theme::film;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug)]
struct Flake {
    at: Pos2,
    r: f32,
    alpha: f32,
    /// 0 uzak, 1 yakın
    near: f32,
    turn: f32,
}

fn flake(i: u32, area: Rect, time: f32) -> Flake {
    // çoğu uzakta ve küçük, birkaçı yakında ve iri
    let near = pick(i, 1).powf(2.2);
    let edge = 24.0;
    let fall = time * (16.0 + 44.0 * near) * (0.85 + 0.3 * pick(i, 2));
    let sway = (time * (0.35 + 0.5 * pick(i, 3)) + pick(i, 4) * TAU).sin() * (6.0 + 16.0 * near);
    // hafif rüzgâr: yakındakiler daha çok sürüklenir
    let wind = time * (3.0 + 9.0 * near) + sway;
    let (w, h) = (area.width() + 2.0 * edge, area.height() + 2.0 * edge);
    Flake {
        at: pos2(
            area.left() - edge + (pick(i, 5) * w + wind).rem_euclid(w),
            area.top() - edge + (pick(i, 6) * h + fall).rem_euclid(h),
        ),
        r: 1.1 + 3.4 * near,
        alpha: 0.35 + 0.5 * pick(i, 7),
        near,
        turn: pick(i, 8) * TAU + time * (pick(i, 9) - 0.5) * 0.9,
    }
}

/// Altı kollu kar kristali
fn crystal(p: &Painter, f: &Flake, r: f32, color: Color32) {
    let s = Stroke::new(1.1_f32, color);
    for k in 0..6 {
        let a = f.turn + k as f32 / 6.0 * TAU;
        p.line_segment([f.at, f.at + dir(a) * r], s);
        let knee = f.at + dir(a) * r * 0.55;
        for side in [-0.9, 0.9] {
            p.line_segment([knee, knee + dir(a + side) * r * 0.36], s);
        }
    }
}

fn flakes(p: &Painter, r: Rect, time: f32, dark: bool) {
    // beyaz zeminde kar da mavimsi görünür
    let color = if dark {
        Color32::from_rgb(236, 244, 255)
    } else {
        Color32::from_rgb(128, 172, 222)
    };
    let n = (r.area() / 7000.0).clamp(10.0, 190.0) as u32;
    let mut m = Mesh::default();
    for i in 0..n {
        let f = flake(i, r, time);
        let a = |k: f32| film(color, (f.alpha * k * 255.0) as u8);
        if f.near > 0.6 && i % 3 == 0 {
            crystal(p, &f, f.r * 2.0, a(0.75));
        } else {
            soft_dot(&mut m, f.at, f.r * 1.7, a(1.0));
        }
    }
    p.add(Shape::mesh(m));
}

/// `v.floor`: alt çubuğun üst kenarı; kar oraya birikir
pub fn paint(p: &Painter, v: &View) {
    let r = v.rect;
    if v.has_land() {
        let (far, near, tree, cap) = if v.dark {
            (
                v.land(74, 104, 152),
                v.land(150, 182, 224),
                v.land(16, 32, 54),
                v.land(150, 180, 220),
            )
        } else {
            (
                v.land(188, 212, 240),
                Color32::WHITE,
                v.land(110, 146, 184),
                v.land(250, 253, 255),
            )
        };
        let ka = |a: u8| if v.dark { a } else { a.saturating_add(50) };
        let back = |x: f32| ridge(x, v.floor + 4.0, 92.0, 1.0);
        ground(p, r, back, film(far, ka(84)), film(far, ka(30)));
        let n = (r.width() / 74.0) as u32;
        for i in 0..n {
            // kümeler: arada boşluklar kalsın
            if pick(i, 20) < 0.34 {
                continue;
            }
            let x = r.left() + (i as f32 + 0.15 + 0.7 * pick(i, 21)) * 74.0;
            let mut m = Mesh::default();
            pine(
                &mut m,
                pos2(x, back(x) + 7.0),
                30.0 + 38.0 * pick(i, 22),
                film(tree, 190),
                Some(film(cap, 150)),
            );
            p.add(Shape::mesh(m));
        }
        ground(
            p,
            r,
            |x| ridge(x, v.floor + 6.0, 40.0, 3.0),
            film(near, ka(150)),
            film(near, ka(60)),
        );
    }
    flakes(p, r, v.time, v.dark);
}

pub fn preview(p: &Painter, r: Rect, dark: bool) {
    let color = if dark {
        Color32::WHITE
    } else {
        Color32::from_rgb(120, 166, 220)
    };
    let mut m = Mesh::default();
    for i in 0..26 {
        let at = r.min + vec2(pick(i, 30) * r.width(), pick(i, 31) * r.height());
        soft_dot(&mut m, at, 1.4 + 1.6 * pick(i, 32), film(color, 210));
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flakes_fall_and_never_leave_the_window() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
        for i in 0..190 {
            // günlerce açık kalsa da
            for t in [0.0, 3.7, 900.0, 200_000.0] {
                let f = flake(i, area, t);
                assert!(area.expand(24.5).contains(f.at), "{i} {t} {f:?}");
            }
            let (a, b) = (flake(i, area, 5.0), flake(i, area, 5.1));
            let dy = b.at.y - a.at.y;
            assert!((1.0..8.0).contains(&dy) || dy < -700.0, "{i}: {dy}");
        }
    }

    #[test]
    fn snow_covers_the_window_evenly() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 1000.0));
        let mut quarter = [0; 4];
        for i in 0..200 {
            let f = flake(i, area, 42.0);
            quarter[(f.at.x > 500.0) as usize + 2 * (f.at.y > 500.0) as usize] += 1;
        }
        assert!(quarter.iter().all(|n| *n > 28), "{quarter:?}");
    }
}
