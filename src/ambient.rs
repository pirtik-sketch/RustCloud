//! Rust, ambient.rs, kapaktan arka plan — kapağı küçültüp bulanıklaştırır, baskın canlı rengi bulur (saf hesap, testli)
//! ve bulanık kapağı pencereye yavaşça süzülen bir zemin olarak çizer.

use eframe::egui::{self, pos2, vec2, Color32, Painter, Rect, TextureId};

/// Bulanık kapağın kenarı (piksel); ekrana büyütülünce yumuşak görünür, bellekte birkaç KB tutar
pub const SIZE: usize = 48;

/// Kapağı SIZE×SIZE'a indir, bulanıklaştır, rengi biraz canlandır → RGBA
pub fn blur_cover(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let n = SIZE;
    let mut px = vec![[0.0f32; 3]; n * n];
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return vec![0; n * n * 4];
    }
    for (i, out) in px.iter_mut().enumerate() {
        let (x, y) = (i % n, i / n);
        let (x0, y0) = (x * w / n, y * h / n);
        let (x1, y1) = (
            ((x + 1) * w / n).clamp(x0 + 1, w.max(x0 + 1)),
            ((y + 1) * h / n).clamp(y0 + 1, h.max(y0 + 1)),
        );
        let mut c = 0.0;
        for sy in y0..y1.min(h) {
            for sx in x0..x1.min(w) {
                let o = (sy * w + sx) * 4;
                for k in 0..3 {
                    out[k] += rgba[o + k] as f32;
                }
                c += 1.0;
            }
        }
        for v in out.iter_mut() {
            *v /= f32::max(c, 1.0);
        }
    }
    // üç geçişli kutu bulanıklığı ≈ gauss
    for _ in 0..3 {
        px = box_pass(&px, n, 5, true);
        px = box_pass(&px, n, 5, false);
    }
    let mut out = Vec::with_capacity(n * n * 4);
    for p in px {
        let g = p[0] * 0.3 + p[1] * 0.59 + p[2] * 0.11;
        for v in p {
            out.push((g + (v - g) * 1.35).clamp(0.0, 255.0) as u8);
        }
        out.push(255);
    }
    out
}

fn box_pass(px: &[[f32; 3]], n: usize, r: i32, horizontal: bool) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0f32; 3]; px.len()];
    for (i, o) in out.iter_mut().enumerate() {
        let (x, y) = ((i % n) as i32, (i / n) as i32);
        for d in -r..=r {
            let (sx, sy) = if horizontal { (x + d, y) } else { (x, y + d) };
            let (sx, sy) = (
                sx.clamp(0, n as i32 - 1) as usize,
                sy.clamp(0, n as i32 - 1) as usize,
            );
            for k in 0..3 {
                o[k] += px[sy * n + sx][k];
            }
        }
        for v in o.iter_mut() {
            *v /= (2 * r + 1) as f32;
        }
    }
    out
}

/// (ton, doygunluk, parlaklık), hepsi 0..1
pub fn hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let h = if d <= 1e-6 {
        0.0
    } else if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, if mx <= 1e-6 { 0.0 } else { d / mx }, mx)
}

fn rgb(h: f32, s: f32, v: f32) -> Color32 {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let f = h6.fract();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    let (r, g, b) = match h6 as u32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let u = |x: f32| (x * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(u(r), u(g), u(b))
}

/// Kapağın baskın canlı rengi, vurgu olarak kullanılabilecek parlaklıkta. Gri/siyah-beyaz kapakta None.
pub fn vivid(rgba: &[u8], w: usize, h: usize) -> Option<Color32> {
    const BINS: usize = 24;
    let mut bins = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); BINS]; // ağırlık, sin, cos (ton), doygunluk
    let total = w * h;
    if total == 0 || rgba.len() < total * 4 {
        return None;
    }
    let step = (total / 6000).max(1);
    let mut seen = 0.0;
    for i in (0..total).step_by(step) {
        let o = i * 4;
        let (hh, s, v) = hsv(
            rgba[o] as f32 / 255.0,
            rgba[o + 1] as f32 / 255.0,
            rgba[o + 2] as f32 / 255.0,
        );
        seen += 1.0;
        let wgt = s * s * v;
        if s < 0.2 || v < 0.15 {
            continue;
        }
        let b = &mut bins[((hh * BINS as f32) as usize).min(BINS - 1)];
        let a = hh * std::f32::consts::TAU;
        b.0 += wgt;
        b.1 += a.sin() * wgt;
        b.2 += a.cos() * wgt;
        b.3 += s * wgt;
    }
    // komşu kovalarla birlikte en ağır ton
    let at = |i: usize| bins[i % BINS];
    let best = (0..BINS).max_by(|&a, &b| {
        let f = |i: usize| at(i).0 + 0.5 * (at(i + 1).0 + at(i + BINS - 1).0);
        f(a).total_cmp(&f(b))
    })?;
    let b = bins[best];
    if b.0 / f32::max(seen, 1.0) < 0.01 {
        return None;
    }
    let hue = b.1.atan2(b.2) / std::f32::consts::TAU;
    let s = (b.3 / b.0).clamp(0.45, 0.82);
    Some(rgb(hue, s, 0.96))
}

/// Temanın köşelerden yayılan ışıkları: (u, v) noktasının rengi (0..1). `strength`: ışıkların zemine karışma oranı.
/// `phase` ilerledikçe ışık kümeleri yavaşça gezinir.
pub fn glow_at(base: Color32, glow: &[Color32; 3], u: f32, v: f32, phase: f32, strength: f32) -> Color32 {
    // (merkez x, merkez y, yarıçap, ağırlık)
    const SPOTS: [(f32, f32, f32, f32); 3] = [
        (0.06, -0.05, 0.62, 1.0),
        (0.98, 0.10, 0.58, 0.85),
        (0.62, 1.10, 0.60, 0.75),
    ];
    let mut c = [base.r() as f32, base.g() as f32, base.b() as f32];
    for (n, (g, (x, y, rad, w))) in glow.iter().zip(SPOTS).enumerate() {
        let k = n as f32;
        let dx = u - x - 0.06 * (phase * 0.09 + k * 2.1).sin();
        let dy = v - y - 0.06 * (phase * 0.07 + k * 1.3).cos();
        let t = (-(dx * dx + dy * dy) / (rad * rad) * 2.2).exp() * w * strength;
        for (a, b) in c.iter_mut().zip([g.r(), g.g(), g.b()]) {
            *a += (b as f32 - *a) * t;
        }
    }
    Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)
}

/// Işıkları pencerenin tamamına yay
pub fn paint_glow(p: &Painter, r: Rect, base: Color32, glow: &[Color32; 3], phase: f32, strength: f32) {
    const NX: usize = 18;
    const NY: usize = 12;
    let mut mesh = egui::Mesh::default();
    for j in 0..=NY {
        for i in 0..=NX {
            let (u, v) = (i as f32 / NX as f32, j as f32 / NY as f32);
            mesh.colored_vertex(
                pos2(r.left() + u * r.width(), r.top() + v * r.height()),
                glow_at(base, glow, u, v, phase, strength),
            );
        }
    }
    grid_triangles(&mut mesh, NX as u32, NY as u32);
    p.add(egui::Shape::mesh(mesh));
}

/// (nx+1)×(ny+1) köşeli ızgarayı üçgenlere böl
fn grid_triangles(mesh: &mut egui::Mesh, nx: u32, ny: u32) {
    let row = nx + 1;
    for j in 0..ny {
        for i in 0..nx {
            let k = j * row + i;
            mesh.add_triangle(k, k + 1, k + row);
            mesh.add_triangle(k + 1, k + row + 1, k + row);
        }
    }
}

/// Bulanık kapağı `r` alanına çizer. `phase` saniye cinsinden süzülme zamanı (sabitse hareketsiz),
/// `pulse` 0..1 müziğin itmesi, `alpha` 0..1 geçiş saydamlığı.
pub fn paint(p: &Painter, r: Rect, tex: TextureId, phase: f32, pulse: f32, alpha: f32) {
    const NX: usize = 12;
    const NY: usize = 8;
    let a = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
    if a == 0 {
        return;
    }
    let mut mesh = egui::Mesh::with_texture(tex);
    let (sin, cos) = (phase * 0.035).sin_cos();
    let zoom = 0.72 - 0.05 * pulse;
    for j in 0..=NY {
        for i in 0..=NX {
            let (u, v) = (i as f32 / NX as f32, j as f32 / NY as f32);
            let (x, y) = (u - 0.5, v - 0.5);
            // yavaş dönme + dalgalanma: durağan görünmeyen ama dikkat dağıtmayan hareket
            let wob = 0.09 * (phase * 0.11 + v * 4.0).sin();
            let wob2 = 0.09 * (phase * 0.13 + u * 4.6).cos();
            let uv = vec2(
                (x * cos - y * sin) * zoom + wob,
                (x * sin + y * cos) * zoom + wob2,
            );
            mesh.vertices.push(egui::epaint::Vertex {
                pos: pos2(r.left() + u * r.width(), r.top() + v * r.height()),
                uv: pos2(0.5 + uv.x, 0.5 + uv.y),
                color: Color32::from_rgba_premultiplied(a, a, a, a),
            });
        }
    }
    grid_triangles(&mut mesh, NX as u32, NY as u32);
    p.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, c: [u8; 3]) -> Vec<u8> {
        (0..w * h).flat_map(|_| [c[0], c[1], c[2], 255]).collect()
    }

    #[test]
    fn blur_keeps_size_and_flat_colour() {
        let out = blur_cover(&solid(300, 300, [120, 120, 120]), 300, 300);
        assert_eq!(out.len(), SIZE * SIZE * 4);
        assert!(out
            .chunks_exact(4)
            .all(|p| p[3] == 255 && (p[0] as i32 - 120).abs() <= 1));
        // küçük, kare olmayan ve bozuk girdiler çökmemeli
        assert_eq!(blur_cover(&solid(7, 3, [9, 9, 9]), 7, 3).len(), SIZE * SIZE * 4);
        assert_eq!(blur_cover(&[1, 2, 3], 100, 100).len(), SIZE * SIZE * 4);
    }

    #[test]
    fn blur_softens_edges() {
        let mut img = solid(96, 96, [0, 0, 0]);
        for y in 0..96 {
            for x in 48..96 {
                let o = (y * 96 + x) * 4;
                img[o..o + 3].fill(200);
            }
        }
        let out = blur_cover(&img, 96, 96);
        let row = &out[SIZE * 24 * 4..SIZE * 25 * 4];
        let jump = row
            .chunks_exact(4)
            .zip(row.chunks_exact(4).skip(1))
            .map(|(a, b)| (a[0] as i32 - b[0] as i32).abs())
            .max()
            .unwrap();
        assert!(jump < 25, "komşu farkı {jump}");
    }

    #[test]
    fn vivid_finds_hue_and_ignores_grey() {
        assert_eq!(vivid(&solid(50, 50, [90, 90, 90]), 50, 50), None);
        assert_eq!(vivid(&solid(50, 50, [0, 0, 0]), 50, 50), None);
        let c = vivid(&solid(50, 50, [20, 60, 160]), 50, 50).unwrap();
        assert!(c.b() > c.r() && c.b() > c.g() && c.b() > 200, "{c:?}");
        // kırmızı tonun 0/1 sınırında ortalaması bozulmamalı
        let mut img = solid(50, 50, [200, 10, 30]);
        img.extend(solid(50, 50, [200, 30, 10]));
        let c = vivid(&img, 50, 100).unwrap();
        assert!(c.r() > 200 && c.g() < 110 && c.b() < 110, "{c:?}");
    }
}
