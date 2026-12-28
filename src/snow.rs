//! Rust, snow.rs, "Kar" temasının manzarası — yağan kar, altta karlı tepeler ve çamlar. Hepsi hesapla çizilir, resim
//! dosyası yok. Her tanenin yeri yalnızca zamana bağlıdır: saklanan durum yoktur, zaman durursa kar havada asılı kalır.

use crate::theme::film;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::TAU;

/// Bu görünümde kar yağar
pub const LOOK: &str = "snow";

/// Tanenin değişmeyen özelliklerinden biri, 0..1
fn pick(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9e37_79b1) ^ salt.wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 15)).wrapping_mul(0x2c1b_3c6d);
    x = (x ^ (x >> 12)).wrapping_mul(0x297a_2d39);
    ((x ^ (x >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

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

/// Ortası dolu, kenarı eriyen yuvarlak
fn soft_dot(m: &mut Mesh, c: Pos2, r: f32, color: Color32) {
    const SIDES: u32 = 10;
    let mid = m.vertices.len() as u32;
    m.colored_vertex(c, color);
    for k in 0..SIDES {
        let a = k as f32 / SIDES as f32 * TAU;
        m.colored_vertex(c + vec2(a.cos(), a.sin()) * r, Color32::TRANSPARENT);
        m.add_triangle(mid, mid + 1 + k, mid + 1 + (k + 1) % SIDES);
    }
}

/// Altı kollu kar kristali
fn crystal(p: &Painter, f: &Flake, r: f32, color: Color32) {
    let s = Stroke::new(1.1_f32, color);
    for k in 0..6 {
        let a = f.turn + k as f32 / 6.0 * TAU;
        let dir = |a: f32| vec2(a.cos(), a.sin());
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

/// Tepenin `x`teki üst çizgisi
fn ridge(x: f32, base: f32, height: f32, k: f32) -> f32 {
    base - height * (0.5 + 0.3 * (x * 0.0047 + k * 2.1).sin() + 0.2 * (x * 0.0113 + k * 4.7).sin())
}

fn hill(p: &Painter, r: Rect, base: f32, height: f32, k: f32, top: Color32, foot: Color32) {
    let mut m = Mesh::default();
    let steps = (r.width() / 14.0).ceil().max(1.0) as u32;
    for i in 0..=steps {
        let x = r.left() + r.width() * i as f32 / steps as f32;
        let y = ridge(x, base, height, k);
        // en üstteki ince geçiş kenarı yumuşatır
        m.colored_vertex(pos2(x, y - 1.5), Color32::TRANSPARENT);
        m.colored_vertex(pos2(x, y), top);
        m.colored_vertex(pos2(x, r.bottom()), foot);
        if i > 0 {
            let b = i * 3;
            for q in 0..2 {
                m.add_triangle(b - 3 + q, b + q, b - 2 + q);
                m.add_triangle(b + q, b + 1 + q, b - 2 + q);
            }
        }
    }
    p.add(Shape::mesh(m));
}

fn pine(p: &Painter, foot: Pos2, h: f32, tree: Color32, snow: Color32) {
    let mut m = Mesh::default();
    let mut tri = |a: Pos2, b: Pos2, c: Pos2, color: Color32| {
        let n = m.vertices.len() as u32;
        for v in [a, b, c] {
            m.colored_vertex(v, color);
        }
        m.add_triangle(n, n + 1, n + 2);
    };
    for k in 0..4 {
        // alttan üste daralan dört kat, her katın tepesinde kar
        let t = k as f32 / 4.0;
        let (w, y) = (h * 0.27 * (1.0 - t * 0.72), foot.y - h * (0.08 + t * 0.62));
        let tip = pos2(foot.x, y - h * 0.32);
        let (l, r) = (pos2(foot.x - w, y), pos2(foot.x + w, y));
        tri(tip, l, r, tree);
        tri(tip, tip + (l - tip) * 0.5, tip + (r - tip) * 0.36, snow);
    }
    p.add(Shape::mesh(m));
}

/// Manzaranın tamamı. `floor`: alt çubuğun üst kenarı; kar oraya birikir.
pub fn paint(p: &Painter, r: Rect, floor: f32, time: f32, dark: bool) {
    // mini oynatıcı ve köşe hapında yalnızca kar
    if r.height() > 400.0 {
        let c = Color32::from_rgb;
        let (far, near, tree, cap) = if dark {
            (c(74, 104, 152), c(150, 182, 224), c(16, 32, 54), c(150, 180, 220))
        } else {
            (
                c(188, 212, 240),
                c(255, 255, 255),
                c(110, 146, 184),
                c(250, 253, 255),
            )
        };
        let ka = |a: u8| if dark { a } else { a.saturating_add(50) };
        hill(p, r, floor + 4.0, 92.0, 1.0, film(far, ka(84)), film(far, ka(30)));
        let n = (r.width() / 74.0) as u32;
        for i in 0..n {
            // kümeler: arada boşluklar kalsın
            if pick(i, 20) < 0.34 {
                continue;
            }
            let x = r.left() + (i as f32 + 0.15 + 0.7 * pick(i, 21)) * 74.0;
            let y = ridge(x, floor + 4.0, 92.0, 1.0) + 7.0;
            let h = 30.0 + 38.0 * pick(i, 22);
            pine(p, pos2(x, y), h, film(tree, 190), film(cap, 150));
        }
        hill(
            p,
            r,
            floor + 6.0,
            40.0,
            3.0,
            film(near, ka(150)),
            film(near, ka(60)),
        );
    }
    flakes(p, r, time, dark);
}

/// Tema kartındaki küçük önizleme
pub fn preview(p: &Painter, r: Rect, dark: bool) {
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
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
