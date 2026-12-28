//! Rust, raster.rs, ekran dışı çizim — egui'nin üçgenlere bölünmüş çizimini ekran kartı olmadan resme döker.
//! Paylaşım resmi için: pencerenin boyundan bağımsız, her bilgisayarda aynı sonuç. Karıştırma egui'ninkiyle aynı
//! (önceden çarpılmış renk, gamma uzayı).

use eframe::egui::epaint::{ClippedPrimitive, ImageDelta, Mesh, Primitive, Vertex};
use eframe::egui::{self, Color32, ColorImage, ImageData, Rect, TextureId};
use std::collections::HashMap;

/// Verilen boyda (nokta) çizdirir ve `scale` kat büyük resim üretir. `draw` iki kez çağrılır: ilkinde yazı tipi ve
/// dokular hazırlanır.
pub fn paint(
    ctx: &egui::Context,
    size: egui::Vec2,
    scale: f32,
    background: Color32,
    mut draw: impl FnMut(&egui::Painter, Rect),
) -> ColorImage {
    let rect = Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    let mut prims = Vec::new();
    ctx.set_pixels_per_point(scale);
    for _ in 0..3 {
        let raw = egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            draw(&ctx.layer_painter(egui::LayerId::background()), rect)
        });
        for (id, d) in out.textures_delta.set {
            apply(&mut textures, id, d);
        }
        prims = ctx.tessellate(out.shapes, scale);
    }
    let px = |v: f32| (v * scale).round() as usize;
    let mut img = ColorImage::new([px(size.x), px(size.y)], background);
    for p in &prims {
        clip_and_fill(&mut img, p, scale, &textures);
    }
    img
}

fn apply(all: &mut HashMap<TextureId, ColorImage>, id: TextureId, d: ImageDelta) {
    let part = match d.image {
        ImageData::Color(c) => (*c).clone(),
        ImageData::Font(f) => ColorImage {
            size: f.size,
            pixels: f.srgba_pixels(None).collect(),
        },
    };
    let Some([x, y]) = d.pos else {
        all.insert(id, part);
        return;
    };
    // yazı tipi dokusuna sonradan eklenen harfler
    let Some(full) = all.get_mut(&id) else { return };
    let [w, h] = part.size;
    if x + w > full.size[0] || y + h > full.size[1] {
        return;
    }
    for row in 0..h {
        let to = (y + row) * full.size[0] + x;
        full.pixels[to..to + w].copy_from_slice(&part.pixels[row * w..(row + 1) * w]);
    }
}

fn clip_and_fill(
    img: &mut ColorImage,
    p: &ClippedPrimitive,
    scale: f32,
    tex: &HashMap<TextureId, ColorImage>,
) {
    let Primitive::Mesh(m) = &p.primitive else { return };
    let Some(t) = tex.get(&m.texture_id) else { return };
    let [w, h] = img.size;
    let edge = |v: f32, max: usize| (v * scale).round().clamp(0.0, max as f32) as i32;
    let clip = [
        edge(p.clip_rect.left(), w),
        edge(p.clip_rect.top(), h),
        edge(p.clip_rect.right(), w),
        edge(p.clip_rect.bottom(), h),
    ];
    fill(img, m, scale, clip, t);
}

fn fill(img: &mut ColorImage, m: &Mesh, scale: f32, clip: [i32; 4], tex: &ColorImage) {
    let stride = img.size[0];
    for tri in m.indices.chunks_exact(3) {
        let mut v: [Vertex; 3] = [
            m.vertices[tri[0] as usize],
            m.vertices[tri[1] as usize],
            m.vertices[tri[2] as usize],
        ];
        for x in &mut v {
            x.pos = (x.pos.to_vec2() * scale).to_pos2();
        }
        let area = cross(v[0], v[1], v[2]);
        if area.abs() < 1e-9 {
            continue;
        }
        if area < 0.0 {
            v.swap(1, 2);
        }
        let area = area.abs();
        let xs = v.map(|p| p.pos.x);
        let ys = v.map(|p| p.pos.y);
        let lo = |a: [f32; 3]| a[0].min(a[1]).min(a[2]);
        let hi = |a: [f32; 3]| a[0].max(a[1]).max(a[2]);
        let x0 = ((lo(xs) - 0.5).ceil() as i32).max(clip[0]);
        let x1 = ((hi(xs) - 0.5).floor() as i32 + 1).min(clip[2]);
        let y0 = ((lo(ys) - 0.5).ceil() as i32).max(clip[1]);
        let y1 = ((hi(ys) - 0.5).floor() as i32 + 1).min(clip[3]);
        // ortak kenardaki piksel iki üçgene birden girmesin
        let own = |a: Vertex, b: Vertex| {
            let (dx, dy) = (b.pos.x - a.pos.x, b.pos.y - a.pos.y);
            dy < 0.0 || (dy == 0.0 && dx > 0.0)
        };
        let own = [own(v[1], v[2]), own(v[2], v[0]), own(v[0], v[1])];
        let col = v.map(|p| p.color.to_array().map(f32::from));
        for y in y0..y1 {
            for x in x0..x1 {
                let q = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                let e = |a: Vertex, b: Vertex| {
                    (b.pos.x - a.pos.x) * (q.y - a.pos.y) - (b.pos.y - a.pos.y) * (q.x - a.pos.x)
                };
                let k = [e(v[1], v[2]), e(v[2], v[0]), e(v[0], v[1])];
                if (0..3).any(|i| k[i] < 0.0 || (k[i] == 0.0 && !own[i])) {
                    continue;
                }
                let k = k.map(|e| e / area);
                let uv = egui::pos2(
                    k[0] * v[0].uv.x + k[1] * v[1].uv.x + k[2] * v[2].uv.x,
                    k[0] * v[0].uv.y + k[1] * v[1].uv.y + k[2] * v[2].uv.y,
                );
                let t = sample(tex, uv);
                let at = y as usize * stride + x as usize;
                let under = img.pixels[at].to_array().map(f32::from);
                let mut src = [0.0f32; 4];
                for c in 0..4 {
                    src[c] = (k[0] * col[0][c] + k[1] * col[1][c] + k[2] * col[2][c]) * t[c] / 255.0;
                }
                let keep = 1.0 - src[3] / 255.0;
                let mut out = [0u8; 4];
                for c in 0..4 {
                    out[c] = (src[c] + under[c] * keep + 0.5).clamp(0.0, 255.0) as u8;
                }
                img.pixels[at] = Color32::from_rgba_premultiplied(out[0], out[1], out[2], out[3]);
            }
        }
    }
}

fn cross(a: Vertex, b: Vertex, c: Vertex) -> f32 {
    (b.pos.x - a.pos.x) * (c.pos.y - a.pos.y) - (b.pos.y - a.pos.y) * (c.pos.x - a.pos.x)
}

/// Çift doğrusal örnekleme; kenarda en yakın piksel
fn sample(t: &ColorImage, uv: egui::Pos2) -> [f32; 4] {
    let [w, h] = t.size;
    if w == 0 || h == 0 {
        return [255.0; 4];
    }
    let (x, y) = (uv.x * w as f32 - 0.5, uv.y * h as f32 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |x: f32, y: f32| {
        let i = x.clamp(0.0, w as f32 - 1.0) as usize;
        let j = y.clamp(0.0, h as f32 - 1.0) as usize;
        t.pixels[j * w + i].to_array().map(f32::from)
    };
    let (x, y) = (x.floor(), y.floor());
    let (a, b, c, d) = (at(x, y), at(x + 1.0, y), at(x, y + 1.0), at(x + 1.0, y + 1.0));
    std::array::from_fn(|k| {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bottom = c[k] + (d[k] - c[k]) * fx;
        top + (bottom - top) * fy
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn shapes_land_where_they_should() {
        let ctx = egui::Context::default();
        let img = paint(&ctx, vec2(40.0, 30.0), 2.0, Color32::BLACK, |p, r| {
            p.rect_filled(r, 0.0, Color32::from_rgb(10, 20, 30));
            p.rect_filled(
                Rect::from_min_size(pos2(10.0, 10.0), vec2(20.0, 10.0)),
                0.0,
                Color32::from_rgba_premultiplied(100, 0, 0, 128),
            );
        });
        assert_eq!(img.size, [80, 60]);
        let at = |x: usize, y: usize| img.pixels[y * 80 + x];
        assert_eq!(at(4, 4), Color32::from_rgb(10, 20, 30));
        // yarı saydam kutunun ortası: köşegen boyunca iki kez boyanmış piksel yok
        for i in 0..30 {
            let c = at(24 + i, 24 + i / 2);
            assert!(
                (c.r() as i32 - 105).abs() <= 1 && (c.g() as i32 - 10).abs() <= 1,
                "{i} {c:?}"
            );
        }
        assert!(img.pixels.iter().all(|c| c.a() == 255));
    }

    #[test]
    fn text_is_drawn() {
        let ctx = egui::Context::default();
        let img = paint(&ctx, vec2(120.0, 40.0), 1.0, Color32::BLACK, |p, _| {
            p.text(
                pos2(4.0, 4.0),
                egui::Align2::LEFT_TOP,
                "2026",
                egui::FontId::proportional(24.0),
                Color32::WHITE,
            );
        });
        let lit = img.pixels.iter().filter(|c| c.r() > 200).count();
        assert!((60..1500).contains(&lit), "{lit}");
    }
}
