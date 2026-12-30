//! Rust, scene/mod.rs, temaların yaşayan manzaraları — kar, kiraz yaprakları, kutup ışığı, camda yağmur ve yılbaşının
//! havai fişekleri. Hepsi hesapla çizilir, resim dosyası yok. Her şeyin yeri yalnızca zamana bağlıdır: saklanan durum
//! yoktur, zaman durursa manzara da donar.

mod aurora;
pub mod fireworks;
mod petals;
mod rain;
mod snow;

use crate::theme::{film, mix};
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    Snow,
    Petals,
    Aurora,
    Rain,
}

/// Ayarda "manzara yok"
pub const OFF: &str = "off";

impl Scene {
    pub const ALL: [Scene; 4] = [Scene::Snow, Scene::Petals, Scene::Aurora, Scene::Rain];

    /// Ayar dosyasındaki adı
    pub fn key(self) -> &'static str {
        match self {
            Scene::Snow => "snow",
            Scene::Petals => "petals",
            Scene::Aurora => "aurora",
            Scene::Rain => "rain",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Scene::Snow => t!("Kar", "Snow"),
            Scene::Petals => t!("Kiraz yaprakları", "Cherry petals"),
            Scene::Aurora => t!("Kutup ışığı", "Northern lights"),
            Scene::Rain => t!("Camda yağmur", "Rain on glass"),
        }
    }

    /// Temanın kendi manzarası
    pub fn of_look(look: &str) -> Option<Scene> {
        match look {
            "snow" => Some(Scene::Snow),
            "sakura" => Some(Scene::Petals),
            "aurora" => Some(Scene::Aurora),
            "rain" => Some(Scene::Rain),
            _ => None,
        }
    }

    /// Kullanıcının seçimi (boş: temanınki) ve temaya göre görünecek manzara
    pub fn chosen(look: &str, pick: &str) -> Option<Scene> {
        match pick {
            "" => Scene::of_look(look),
            _ => Scene::ALL.into_iter().find(|s| s.key() == pick),
        }
    }
}

/// Manzaranın çizileceği yer ve hava
#[derive(Clone, Copy)]
pub struct View {
    pub rect: Rect,
    /// alt çubuğun üst kenarı: yer çizgisi
    pub floor: f32,
    pub time: f32,
    pub dark: bool,
    /// başka bir temaya konan manzara o temanın sayfa rengine yaklaşır
    pub blend: Option<Color32>,
}

impl View {
    /// Tepeler ve ağaçlar yalnızca pencere yeterince yüksekken (mini oynatıcıda yalnızca hava)
    fn has_land(&self) -> bool {
        self.rect.height() > 400.0
    }

    /// Yer renkleri
    fn land(&self, r: u8, g: u8, b: u8) -> Color32 {
        let c = Color32::from_rgb(r, g, b);
        self.blend.map_or(c, |bg| mix(c, bg, 0.42))
    }
}

pub fn paint(s: Scene, p: &Painter, v: &View) {
    match s {
        Scene::Snow => snow::paint(p, v),
        Scene::Petals => petals::paint(p, v),
        Scene::Aurora => aurora::paint(p, v),
        Scene::Rain => rain::paint(p, v),
    }
}

/// Tema kartındaki küçük, duran önizleme
pub fn preview(s: Scene, p: &Painter, r: Rect, dark: bool) {
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    match s {
        Scene::Snow => snow::preview(&p, r, dark),
        Scene::Petals => petals::preview(&p, r, dark),
        Scene::Aurora => aurora::preview(&p, r, dark),
        Scene::Rain => rain::preview(&p, r, dark),
    }
}

// ---------------------------------------------------------------- ortak parçalar

/// `i` numaralı şeyin değişmeyen özelliklerinden biri, 0..1
fn pick(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9e37_79b1) ^ salt.wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 15)).wrapping_mul(0x2c1b_3c6d);
    x = (x ^ (x >> 12)).wrapping_mul(0x297a_2d39);
    ((x ^ (x >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

fn dir(a: f32) -> Vec2 {
    vec2(a.cos(), a.sin())
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rengin 0..1 saydamlıktaki katmanı
fn veil(c: Color32, a: f32) -> Color32 {
    film(c, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Işık gibi üstüne eklenen renk (alfa 0): karanlıkta parlar
fn light(c: Color32, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    let m = |v: u8| (v as f32 * a) as u8;
    Color32::from_rgba_premultiplied(m(c.r()), m(c.g()), m(c.b()), 0)
}

/// Ortası dolu, kenarı eriyen yuvarlak
fn soft_dot(m: &mut Mesh, c: Pos2, r: f32, color: Color32) {
    const SIDES: u32 = 10;
    let mid = m.vertices.len() as u32;
    m.colored_vertex(c, color);
    for k in 0..SIDES {
        let a = k as f32 / SIDES as f32 * TAU;
        m.colored_vertex(c + dir(a) * r, Color32::TRANSPARENT);
        m.add_triangle(mid, mid + 1 + k, mid + 1 + (k + 1) % SIDES);
    }
}

/// `core` oranına kadar düz renk, sonra eriyen yuvarlak; büyük daireler için daha çok kenarlı
fn puff(m: &mut Mesh, c: Pos2, r: Vec2, core: f32, color: Color32) {
    let sides = (10.0 + r.max_elem() * 0.35).min(30.0) as u32;
    let mid = m.vertices.len() as u32;
    m.colored_vertex(c, color);
    for k in 0..sides {
        let d = dir(k as f32 / sides as f32 * TAU);
        m.colored_vertex(c + d * r * core, color);
        m.colored_vertex(c + d * r, Color32::TRANSPARENT);
        let (a, b) = (mid + 1 + k * 2, mid + 1 + (k + 1) % sides * 2);
        m.add_triangle(mid, a, b);
        m.add_triangle(a, a + 1, b);
        m.add_triangle(b, a + 1, b + 1);
    }
}

/// Uca doğru incelen, başı parlak iz
fn streak(m: &mut Mesh, tail: Pos2, head: Pos2, w: f32, color: Color32) {
    let d = head - tail;
    let len = d.length();
    if len < 0.01 {
        return;
    }
    let side = vec2(-d.y, d.x) / len * w * 0.5;
    let n = m.vertices.len() as u32;
    m.colored_vertex(tail, Color32::TRANSPARENT);
    m.colored_vertex(head + side, color);
    m.colored_vertex(head - side, color);
    m.add_triangle(n, n + 1, n + 2);
}

/// Tepenin `x`teki üst çizgisi
fn ridge(x: f32, base: f32, height: f32, k: f32) -> f32 {
    base - height * (0.5 + 0.3 * (x * 0.0047 + k * 2.1).sin() + 0.2 * (x * 0.0113 + k * 4.7).sin())
}

/// `line` çizgisinin altını pencerenin dibine kadar boya
fn ground(p: &Painter, r: Rect, line: impl Fn(f32) -> f32, top: Color32, foot: Color32) {
    let mut m = Mesh::default();
    let steps = (r.width() / 14.0).ceil().max(1.0) as u32;
    for i in 0..=steps {
        let x = r.left() + r.width() * i as f32 / steps as f32;
        let y = line(x);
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

fn triangle(m: &mut Mesh, a: Pos2, b: Pos2, c: Pos2, color: Color32) {
    let n = m.vertices.len() as u32;
    for v in [a, b, c] {
        m.colored_vertex(v, color);
    }
    m.add_triangle(n, n + 1, n + 2);
}

/// Alttan üste daralan dört katlı çam; `cap` verilirse her katın tepesinde kar
fn pine(m: &mut Mesh, foot: Pos2, h: f32, tree: Color32, cap: Option<Color32>) {
    for k in 0..4 {
        let t = k as f32 / 4.0;
        let (w, y) = (h * 0.27 * (1.0 - t * 0.72), foot.y - h * (0.08 + t * 0.62));
        let tip = pos2(foot.x, y - h * 0.32);
        let (l, r) = (pos2(foot.x - w, y), pos2(foot.x + w, y));
        triangle(m, tip, l, r, tree);
        if let Some(c) = cap {
            triangle(m, tip, tip + (l - tip) * 0.5, tip + (r - tip) * 0.36, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_brings_its_own_scene_and_the_setting_overrides_it() {
        assert_eq!(Scene::chosen("snow", ""), Some(Scene::Snow));
        assert_eq!(Scene::chosen("sakura", ""), Some(Scene::Petals));
        assert_eq!(Scene::chosen("cloud", ""), None);
        assert_eq!(Scene::chosen("snow", OFF), None);
        assert_eq!(Scene::chosen("my:3", "rain"), Some(Scene::Rain));
        // elle bozulmuş ayar: manzara yok
        assert_eq!(Scene::chosen("snow", "???"), None);
        for s in Scene::ALL {
            assert_eq!(Scene::chosen("cloud", s.key()), Some(s));
        }
    }

    #[test]
    fn traits_are_spread_and_stable() {
        let mut lo = 0;
        for i in 0..1000 {
            let v = pick(i, 3);
            assert!((0.0..1.0).contains(&v));
            assert_eq!(v, pick(i, 3));
            lo += (v < 0.5) as u32;
        }
        assert!((430..570).contains(&lo), "{lo}");
    }

    #[test]
    fn light_adds_without_covering() {
        let c = light(Color32::from_rgb(200, 100, 50), 0.5);
        assert_eq!((c.r(), c.g(), c.b(), c.a()), (100, 50, 25, 0));
        assert_eq!(light(Color32::WHITE, 2.0).to_array(), [255, 255, 255, 0]);
    }
}
