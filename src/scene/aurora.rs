//! Rust, scene/aurora.rs, "Kutup ışığı" manzarası — dalgalanan ışık perdeleri, yıldızlar, ara sıra bir kayan yıldız,
//! altta karanlık dağlar ve çamlar

use super::{ground, light, pick, pine, ridge, smooth, soft_dot, streak, veil, View};
use crate::theme::mix;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Rect, Shape};
use std::f32::consts::TAU;

/// Perdenin bir sütunu: alt kenarın yüksekliği (0 tepe, 1 yer), boyu ve parlaklığı
#[derive(Clone, Copy, Debug)]
struct Column {
    foot: f32,
    tall: f32,
    glow: f32,
}

/// `u`: soldan sağa 0..1, `k`: kaçıncı perde
fn column(u: f32, k: usize, time: f32) -> Column {
    let q = k as f32;
    let t = time * (1.0 - 0.18 * q);
    let wave = 0.055 * (u * 5.2 + t * 0.11 + q * 2.4).sin()
        + 0.030 * (u * 11.7 - t * 0.17 + q * 1.1).sin()
        + 0.010 * (u * 31.0 + t * 0.42).sin();
    // geniş parlak bölgeler ağır ağır gezinir, ince ışınlar onların içinde titreşir
    let zone = 0.5 + 0.5 * (u * 6.4 - t * 0.13 + q * 1.9 + 1.3 * (t * 0.05 + u * 2.1).sin()).sin();
    let rays = 0.72
        + 0.18 * (u * 74.0 + t * 0.55 + 2.0 * (u * 9.0 - t * 0.2).sin()).sin()
        + 0.10 * (u * 163.0 - t * 0.8).sin();
    Column {
        foot: 0.40 + 0.13 * q + wave,
        tall: 0.27 + 0.09 * zone + 0.03 * (u * 17.0 + t * 0.3 + q).sin(),
        glow: ((0.12 + 0.88 * zone * zone) * rays).clamp(0.0, 1.0),
    }
}

/// Perdenin alttan (0) yukarı (1) doğru parlaklığı
fn rise(h: f32) -> f32 {
    if h < 0.09 {
        smooth(h / 0.09)
    } else {
        (1.0 - (h - 0.09) / 0.91).powf(1.7)
    }
}

fn curtain(p: &Painter, r: Rect, sky: f32, k: usize, time: f32, dark: bool) {
    let c = Color32::from_rgb;
    // alt kenar yeşil, yukarı doğru temanın öbür ışıklarına döner
    let (low, high) = match (k, dark) {
        (0, true) => (c(40, 255, 170), c(140, 80, 255)),
        (1, true) => (c(30, 240, 200), c(50, 120, 255)),
        (_, true) => (c(90, 255, 150), c(30, 170, 220)),
        (0, false) => (c(70, 214, 178), c(182, 150, 246)),
        (1, false) => (c(84, 208, 208), c(140, 176, 252)),
        (_, false) => (c(130, 220, 160), c(120, 204, 228)),
    };
    let power = if dark { 0.28 } else { 0.42 } * (1.0 - 0.2 * k as f32);
    const ROWS: [f32; 7] = [0.0, 0.05, 0.10, 0.24, 0.45, 0.70, 1.0];
    let cols = (r.width() / 9.0).clamp(12.0, 260.0) as u32;
    let rows = ROWS.len() as u32;
    let mut m = Mesh::default();
    for i in 0..=cols {
        let u = i as f32 / cols as f32;
        let q = column(u, k, time);
        for h in ROWS {
            let y = r.top() + sky * (q.foot - q.tall * h);
            // ışınlar yukarı doğru hafifçe yatar
            let x = r.left() + u * r.width() + h * 26.0 * (time * 0.05 + k as f32).sin();
            let (color, a) = (mix(low, high, h), q.glow * rise(h) * power);
            m.colored_vertex(pos2(x, y), if dark { light(color, a) } else { veil(color, a) });
        }
        if i > 0 {
            let b = i * rows;
            for j in 0..rows - 1 {
                m.add_triangle(b - rows + j, b + j, b - rows + j + 1);
                m.add_triangle(b + j, b + j + 1, b - rows + j + 1);
            }
        }
    }
    p.add(Shape::mesh(m));
}

fn stars(p: &Painter, r: Rect, sky: f32, time: f32) {
    let mut m = Mesh::default();
    let n = (r.width() * sky / 9_500.0).clamp(12.0, 150.0) as u32;
    for i in 0..n {
        let at = pos2(
            r.left() + pick(i, 90) * r.width(),
            r.top() + pick(i, 91).powf(1.3) * sky,
        );
        let blink = 0.62 + 0.38 * (time * (0.5 + 1.6 * pick(i, 92)) + pick(i, 93) * TAU).sin();
        let size = 1.0 + 1.5 * pick(i, 94).powi(4);
        soft_dot(
            &mut m,
            at,
            size * 1.5,
            light(
                Color32::from_rgb(214, 236, 255),
                blink * (0.45 + 0.5 * pick(i, 95)),
            ),
        );
    }
    // kayan yıldız: her aralıkta bir tane, belirsiz bir anda
    const EVERY: f32 = 19.0;
    const LIFE: f32 = 0.8;
    let i = (time / EVERY).floor();
    let t = time - i * EVERY - pick(i as u32, 96) * (EVERY - LIFE);
    if (0.0..LIFE).contains(&t) {
        let k = t / LIFE;
        let i = i as u32;
        let from = pos2(
            r.left() + (0.15 + 0.7 * pick(i, 97)) * r.width(),
            r.top() + (0.08 + 0.25 * pick(i, 98)) * sky,
        );
        let way = vec2(if pick(i, 99) < 0.5 { -1.0 } else { 1.0 }, 0.42) * r.width() * 0.22;
        let glow = (k * std::f32::consts::PI).sin();
        streak(
            &mut m,
            from + way * (k - 0.3).max(0.0),
            from + way * k,
            2.2,
            light(Color32::from_rgb(230, 250, 255), glow),
        );
    }
    p.add(Shape::mesh(m));
}

pub fn paint(p: &Painter, v: &View) {
    let r = v.rect;
    let sky = v.floor - r.top();
    if v.dark {
        stars(p, r, sky * 0.8, v.time);
    }
    for k in (0..3).rev() {
        curtain(p, r, sky, k, v.time, v.dark);
    }
    if !v.has_land() {
        return;
    }
    let (far, near, tree, k) = if v.dark {
        (v.land(20, 58, 74), v.land(8, 26, 36), v.land(5, 17, 24), 1.0)
    } else {
        (
            v.land(196, 230, 232),
            v.land(236, 249, 250),
            v.land(120, 172, 178),
            1.0,
        )
    };
    // sivri dağlar: dalganın üstüne üçgen dişler
    let peaks = |x: f32| {
        let tooth = |w: f32, h: f32, s: f32| {
            let u = (x / w + s).rem_euclid(1.0);
            h * (1.0 - (2.0 * u - 1.0).abs())
        };
        v.floor + 2.0 - 34.0 - tooth(310.0, 58.0, 0.2) - tooth(137.0, 24.0, 0.65) - tooth(57.0, 8.0, 0.1)
    };
    ground(p, r, peaks, veil(far, 0.62 * k), veil(far, 0.3 * k));
    let front = |x: f32| ridge(x, v.floor + 6.0, 46.0, 5.3);
    let mut m = Mesh::default();
    for i in 0..(r.width() / 26.0) as u32 {
        if pick(i / 5, 100) < 0.35 || pick(i, 101) < 0.2 {
            continue;
        }
        let x = r.left() + (i as f32 + pick(i, 102)) * 26.0;
        pine(
            &mut m,
            pos2(x, front(x) + 5.0),
            20.0 + 26.0 * pick(i, 103),
            veil(tree, 0.9),
            None,
        );
    }
    p.add(Shape::mesh(m));
    ground(p, r, front, veil(near, 0.9), veil(near, 0.7));
}

pub fn preview(p: &Painter, r: Rect, dark: bool) {
    if dark {
        stars(p, r, r.height(), 3.0);
    }
    for k in (0..3).rev() {
        curtain(p, r, r.height() * 1.25, k, 21.0, dark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curtains_stay_in_the_sky_and_flow_smoothly() {
        for k in 0..3 {
            for t in [0.0, 41.0, 5_000.0, 36_000.0] {
                let mut last: Option<Column> = None;
                for i in 0..=200 {
                    let c = column(i as f32 / 200.0, k, t);
                    assert!((0.2..0.86).contains(&c.foot) && (0.1..0.45).contains(&c.tall));
                    assert!((0.0..=1.0).contains(&c.glow));
                    assert!(c.foot - c.tall > -0.12, "{k} {t} {c:?}");
                    if let Some(l) = last {
                        assert!((c.foot - l.foot).abs() < 0.01);
                    }
                    // bir karede gözle seçilecek sıçrama yok
                    let n = column(i as f32 / 200.0, k, t + 0.033);
                    assert!((n.foot - c.foot).abs() < 0.002 && (n.glow - c.glow).abs() < 0.03);
                    last = Some(c);
                }
            }
        }
    }

    #[test]
    fn light_starts_and_ends_at_nothing() {
        assert_eq!(rise(0.0), 0.0);
        assert!(rise(1.0) < 1e-4);
        assert!(rise(0.09) > 0.99 && rise(0.4) < 0.7);
    }
}
