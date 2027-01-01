//! Rust, raster.rs, ekran dışı çizim — egui'nin üçgenlere bölünmüş çizimini ekran kartı olmadan resme döker.
//! Paylaşım resmi için: pencerenin boyundan bağımsız, her bilgisayarda aynı sonuç. Karıştırma egui'ninkiyle aynı
//! (önceden çarpılmış renk, gamma uzayı).

use eframe::egui::epaint::{ClippedPrimitive, ImageDelta, Mesh, Primitive, Shape, Vertex};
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
        let mut shapes = out.shapes;
        shapes.iter_mut().for_each(|s| unfold(&mut s.shape));
        prims = ctx.tessellate(shapes, scale);
    }
    let px = |v: f32| (v * scale).round() as usize;
    let mut img = ColorImage::new([px(size.x), px(size.y)], background);
    for p in &prims {
        clip_and_fill(&mut img, p, scale, &textures);
    }
    img
}

/// Ucu tam yarım daire olan kutuda egui'nin uçtaki iki noktası neredeyse üst üste biner, iç kenar kendi üstüne
/// katlanır ve yarı saydam renkte ince bir çizgi birkaç kez boyanır. Yuvarlaklığı kıl payı azaltmak yetiyor
fn unfold(s: &mut Shape) {
    match s {
        Shape::Vec(v) => v.iter_mut().for_each(unfold),
        Shape::Rect(r) => {
            let most = (r.rect.width().min(r.rect.height()) / 2.0 - 0.12).max(0.0);
            let c = &mut r.rounding;
            for k in [&mut c.nw, &mut c.ne, &mut c.sw, &mut c.se] {
                *k = k.min(most);
            }
        }
        _ => {}
    }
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

/// Köşeler pikselin bu kadarda birine oturtulur ve kenar hesabı tam sayıyla yapılır. Kesirli hesapta yuvarlama yüzünden
/// ortak kenardaki bazı pikseller iki üçgene birden giriyor, yarı saydam renklerde parlak çizgiler bırakıyordu
const SUB: i64 = 256;

fn fill(img: &mut ColorImage, m: &Mesh, scale: f32, clip: [i32; 4], tex: &ColorImage) {
    let stride = img.size[0];
    let fixed = |v: f32| (f64::from(v) * f64::from(scale) * SUB as f64).round() as i64;
    let vertex = |i: u32| {
        let v = m.vertices[i as usize];
        (v, [fixed(v.pos.x), fixed(v.pos.y)])
    };
    for tri in m.indices.chunks_exact(3) {
        let mut v: [(Vertex, [i64; 2]); 3] = [vertex(tri[0]), vertex(tri[1]), vertex(tri[2])];
        if v.iter().any(|(_, p)| p[0].abs().max(p[1].abs()) > 1 << 26) {
            continue; // resmin çok dışı ya da bozuk sayı
        }
        let mut area = edge(v[0].1, v[1].1, v[2].1);
        if area == 0 {
            continue;
        }
        if area < 0 {
            v.swap(1, 2);
            area = -area;
        }
        // piksel ortası içeride kalan satır ve sütunlar
        let span = |k: usize, from: i32, to: i32| {
            let c = v.map(|(_, p)| p[k]);
            let lo = c[0].min(c[1]).min(c[2]) - SUB / 2;
            let hi = c[0].max(c[1]).max(c[2]) - SUB / 2;
            let first = (lo + SUB - 1).div_euclid(SUB) as i32;
            let last = hi.div_euclid(SUB) as i32 + 1;
            (first.max(from), last.min(to))
        };
        let (x0, x1) = span(0, clip[0], clip[2]);
        let (y0, y1) = span(1, clip[1], clip[3]);
        let sides = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| (v[a].1, v[b].1));
        // ortak kenardaki piksel üçgenlerin yalnızca birinin olsun
        let least = sides.map(|(a, b)| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            i64::from(!(dy < 0 || (dy == 0 && dx > 0)))
        });
        let step = sides.map(|(a, b)| (a[1] - b[1]) * SUB);
        let col = v.map(|(p, _)| p.color.to_array().map(f32::from));
        let uvs = v.map(|(p, _)| p.uv);
        let center = |i: i32| i64::from(i) * SUB + SUB / 2;
        for y in y0..y1 {
            let mut e = sides.map(|(a, b)| edge(a, b, [center(x0), center(y)]));
            for x in x0..x1 {
                let now = e;
                for i in 0..3 {
                    e[i] += step[i];
                }
                if (0..3).any(|i| now[i] < least[i]) {
                    continue;
                }
                let k = now.map(|e| e as f32 / area as f32);
                let uv = egui::pos2(
                    k[0] * uvs[0].x + k[1] * uvs[1].x + k[2] * uvs[2].x,
                    k[0] * uvs[0].y + k[1] * uvs[1].y + k[2] * uvs[2].y,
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

/// a→b kenarına göre q hangi yanda (a, b, q üçgeninin iki katı alanı)
fn edge(a: [i64; 2], b: [i64; 2], q: [i64; 2]) -> i64 {
    (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])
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

    /// İnce uzun, yarı saydam çubuklar (paylaşım kartındaki dalga): hiçbir piksel iki kez boyanmaz
    #[test]
    fn thin_bars_have_no_bright_seams() {
        let ctx = egui::Context::default();
        let film = Color32::from_rgba_premultiplied(92, 92, 92, 92);
        let img = paint(&ctx, vec2(360.0, 200.0), 2.7, Color32::BLACK, |p, _| {
            for k in 0..60 {
                let h = 40.0 + 47.0 * (k as f32 * 0.37).sin().abs();
                let at = pos2(6.3 + k as f32 * 5.83, 100.0);
                p.rect_filled(Rect::from_center_size(at, vec2(3.7, h * 2.0)), 1.85, film);
            }
        });
        let most = img.pixels.iter().map(|c| c.r()).max().unwrap();
        assert!((91..=93).contains(&most), "{most}");
        // içleri de eksiksiz: ortadaki satırda her çubuk bir kez, aralıksız
        let w = img.size[0];
        let row = &img.pixels[w * (img.size[1] / 2)..][..w];
        let full = row.iter().filter(|c| c.r() >= 91).count();
        assert!((60 * 8..=60 * 11).contains(&full), "{full}");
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
