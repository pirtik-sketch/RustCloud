//! Rust, scene/fireworks.rs, havai fişek, konfeti ve kıvılcımlardan yazılan sayılar — yılbaşı gecesi için

use super::{dir, light, pick, puff, smooth, soft_dot, streak, veil};
use crate::theme::mix;
use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};
use std::f32::consts::TAU;

/// Fişeklerin patladığı gök
#[derive(Clone, Copy)]
pub struct Sky {
    pub rect: Rect,
    /// roketlerin çıktığı yer
    pub floor: f32,
    /// karanlıkta kıvılcımlar ışık gibi eklenir, açık zeminde boya gibi sürülür
    pub dark: bool,
    /// 1 = önde, tam parlak; geceleri arkada daha sönük
    pub power: f32,
}

/// En uzun ömürlü fişeğin roket dahil süresi
const LIFE_MAX: f32 = 5.2;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Ball,
    Double,
    Ring,
    Willow,
    Heart,
    Crackle,
}

impl Kind {
    fn of(seed: u32) -> Kind {
        match (pick(seed, 200) * 100.0) as u32 {
            0..=27 => Kind::Ball,
            28..=49 => Kind::Double,
            50..=62 => Kind::Ring,
            63..=78 => Kind::Willow,
            79..=87 => Kind::Heart,
            _ => Kind::Crackle,
        }
    }

    /// (kıvılcım sayısı, ömür, yerçekimi, izin süresi)
    fn traits(self) -> (u32, f32, f32, f32) {
        match self {
            Kind::Ball => (74, 1.9, 30.0, 0.10),
            Kind::Double => (92, 1.9, 28.0, 0.09),
            Kind::Ring => (44, 1.7, 26.0, 0.10),
            Kind::Willow => (62, 3.3, 34.0, 0.34),
            Kind::Heart => (58, 2.1, 22.0, 0.07),
            Kind::Crackle => (70, 2.2, 32.0, 0.06),
        }
    }
}

/// Kıvılcımın patlama merkezinden gideceği yön (uzunluğu en çok 1)
fn aim(kind: Kind, k: u32, n: u32, seed: u32) -> Vec2 {
    let u = (k as f32 + 0.5) / n as f32;
    match kind {
        Kind::Ring => {
            // yana yatmış çember
            let (tilt, lean) = (0.3 + 0.7 * pick(seed, 210), pick(seed, 211) * TAU);
            let q = dir(u * TAU);
            dir(lean) * q.x + dir(lean + TAU / 4.0) * q.y * tilt
        }
        Kind::Heart => {
            let t = u * TAU;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            vec2(x, -y - 2.0) / 17.5
        }
        _ => {
            // küre yüzeyine eşit dağılmış noktaların izdüşümü
            let (n, k) = match kind {
                Kind::Double if k >= 60 => (n - 60, k - 60),
                Kind::Double => (60, k),
                _ => (n, k),
            };
            let z = 1.0 - 2.0 * (k as f32 + 0.5) / n as f32;
            let a = k as f32 * 2.399_963 + pick(seed, 212) * TAU;
            let jitter = 0.88 + 0.24 * pick(seed.wrapping_add(k), 213);
            dir(a) * (1.0 - z * z).sqrt() * jitter
        }
    }
}

fn colors(seed: u32, kind: Kind, dark: bool) -> (Color32, Color32) {
    let c = Color32::from_rgb;
    let all = if dark {
        [
            c(255, 196, 84),
            c(255, 92, 142),
            c(255, 104, 78),
            c(96, 222, 255),
            c(112, 150, 255),
            c(196, 120, 255),
            c(120, 255, 160),
            c(255, 232, 186),
        ]
    } else {
        [
            c(224, 146, 16),
            c(232, 48, 108),
            c(226, 66, 40),
            c(8, 148, 202),
            c(52, 92, 230),
            c(142, 60, 222),
            c(18, 156, 82),
            c(236, 112, 30),
        ]
    };
    let at = |salt: u32| all[(pick(seed, salt) * 7.99) as usize];
    match kind {
        Kind::Willow => (all[0], all[7]),
        Kind::Heart => (all[1], all[1]),
        _ => (at(220), at(221)),
    }
}

/// Patlamadan `a` sn sonra kıvılcımın yeri
fn spark(at: Pos2, way: Vec2, size: f32, gravity: f32, a: f32) -> Pos2 {
    let a = a.max(0.0);
    // hava direnci: hızla açılır, sonra asılı kalır
    at + way * size * (1.0 - (-3.1 * a).exp()) + vec2(0.0, gravity * a * a)
}

/// Dört köşeli küçük parıltı
fn glint(m: &mut Mesh, c: Pos2, r: f32, color: Color32) {
    let n = m.vertices.len() as u32;
    m.colored_vertex(c, color);
    for d in [vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0), vec2(0.0, -1.0)] {
        m.colored_vertex(c + d * r, Color32::TRANSPARENT);
    }
    for k in 0..4 {
        m.add_triangle(n, n + 1 + k, n + 1 + (k + 1) % 4);
    }
}

impl Sky {
    fn ink(&self, c: Color32, a: f32) -> Color32 {
        let a = a * self.power;
        if self.dark {
            light(c, a)
        } else {
            veil(c, a)
        }
    }

    fn unit(&self) -> f32 {
        self.rect.width().min((self.floor - self.rect.top()) * 1.5)
    }

    /// `seed` numaralı fişeğin patlayacağı yer
    fn spot(&self, seed: u32) -> Pos2 {
        let h = self.floor - self.rect.top();
        pos2(
            self.rect.left() + (0.07 + 0.86 * pick(seed, 230)) * self.rect.width(),
            self.rect.top() + (0.10 + 0.42 * pick(seed, 231)) * h,
        )
    }

    fn explode(&self, m: &mut Mesh, at: Pos2, age: f32, seed: u32) {
        let kind = Kind::of(seed);
        let (n, life, gravity, tail) = kind.traits();
        if !(0.0..life).contains(&age) {
            return;
        }
        let size =
            self.unit() * (0.13 + 0.11 * pick(seed, 232)) * if kind == Kind::Ring { 0.85 } else { 1.0 };
        let (c1, c2) = colors(seed, kind, self.dark);
        // patlamanın gözü ve göğe vuran ışığı
        if age < 0.9 {
            let k = (1.0 - age / 0.9).powi(2);
            let r = size * 2.6;
            soft_dot(m, at, r, self.ink(c1, 0.13 * k));
            if age < 0.22 {
                let hot = if self.dark { Color32::WHITE } else { c1 };
                soft_dot(m, at, size * 0.55, self.ink(hot, 0.8 * (1.0 - age / 0.22)));
            }
        }
        let u = age / life;
        let fade = if u < 0.35 {
            1.0
        } else {
            ((1.0 - u) / 0.65).powf(1.25)
        };
        for k in 0..n {
            let inner = kind == Kind::Double && k >= 60;
            let way = aim(kind, k, n, seed) * if inner { 0.52 } else { 1.0 };
            let s = seed.wrapping_mul(97).wrapping_add(k);
            let mut a = fade;
            if u > 0.45 && kind != Kind::Heart {
                a *= 0.62 + 0.38 * (age * 34.0 + pick(s, 233) * TAU).sin();
            }
            let base = if inner { c2 } else { c1 };
            let mut c = mix(base, c2, if inner { 0.0 } else { smooth(u * 1.4 - 0.3) });
            if self.dark {
                c = mix(Color32::WHITE, c, smooth(age / 0.30));
            }
            let head = spark(at, way, size, gravity, age);
            streak(
                m,
                spark(at, way, size, gravity, age - tail),
                head,
                2.4,
                self.ink(c, a),
            );
            glint(m, head, 3.4, self.ink(c, a * 0.9));
            // çıtırdayan küçük beyaz patlamalar
            if kind == Kind::Crackle && u > 0.3 {
                let q = (age * 9.0 + pick(s, 234) * 9.0).fract();
                if q < 0.35 && pick(s.wrapping_add((age * 9.0) as u32), 235) < 0.55 {
                    let w = if self.dark { Color32::WHITE } else { c1 };
                    let off = dir(pick(s, 236) * TAU) * 7.0 * q;
                    glint(m, head + off, 5.5, self.ink(w, 0.9 * (1.0 - q / 0.35) * fade));
                }
            }
        }
    }

    fn rocket(&self, m: &mut Mesh, seed: u32, age: f32) {
        let rise = 0.85 + 0.4 * pick(seed, 237);
        let at = self.spot(seed);
        if age >= rise {
            self.explode(m, at, age - rise, seed);
            return;
        }
        let from = pos2(at.x + (pick(seed, 238) - 0.5) * 90.0, self.floor);
        let place = |t: f32| {
            let u = (t / rise).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - u) * (1.0 - u);
            from + (at - from) * e + vec2((t * 21.0).sin() * 1.6, 0.0)
        };
        let c = Color32::from_rgb(255, 214, 150);
        let c = if self.dark {
            c
        } else {
            Color32::from_rgb(214, 130, 40)
        };
        let a = 0.85 * (1.0 - 0.6 * (age / rise).powi(3));
        streak(m, place(age - 0.16), place(age), 2.6, self.ink(c, a));
        glint(m, place(age), 3.6, self.ink(c, a));
    }

    /// `gap` saniyede bir yükselen roketler; `time` gösteri başından beri geçen süre, `until`ten sonra yenisi çıkmaz
    pub fn show(&self, p: &Painter, time: f32, gap: f32, until: f32, salt: u32) {
        let mut m = Mesh::default();
        let last = (time / gap).floor() as i64;
        let first = ((time - LIFE_MAX) / gap).floor() as i64;
        for i in first.max(0)..=last {
            let seed = (i as u32).wrapping_mul(31).wrapping_add(salt);
            let start = (i as f32 + 0.85 * pick(seed, 239)) * gap;
            if time >= start && start < until {
                self.rocket(&mut m, seed, time - start);
            }
        }
        p.add(Shape::mesh(m));
    }

    /// Roketsiz, doğrudan gökte patlayan fişek (müziğin vuruşu, gece yarısı)
    pub fn burst(&self, p: &Painter, age: f32, seed: u32) {
        let mut m = Mesh::default();
        self.explode(&mut m, self.spot(seed), age, seed);
        p.add(Shape::mesh(m));
    }
}

/// Bir fişek bu kadar sürede söner
pub const BURST_LIFE: f32 = 3.4;

/// Gökten dökülen renkli kâğıtlar; `length` sn sonunda biter
pub fn confetti(p: &Painter, r: Rect, time: f32, length: f32) {
    let c = Color32::from_rgb;
    const N: u32 = 150;
    let ink = [
        c(255, 92, 142),
        c(255, 196, 84),
        c(96, 206, 255),
        c(150, 240, 150),
        c(196, 130, 255),
        c(255, 255, 255),
    ];
    let mut m = Mesh::default();
    for i in 0..N {
        let t = time - pick(i, 250) * length * 0.55;
        if t < 0.0 {
            continue;
        }
        let near = pick(i, 251);
        let y = r.top() - 20.0 + t * (95.0 + 125.0 * near);
        let sway = (t * (1.1 + 1.4 * pick(i, 252)) + pick(i, 253) * TAU).sin() * 26.0;
        let at = pos2(r.left() + pick(i, 254) * r.width() + sway, y);
        if y > r.bottom() + 10.0 {
            continue;
        }
        let out = ((length - time) / 1.5).clamp(0.0, 1.0);
        // dönen kâğıt: yandan bakınca incelir, öbür yüzü daha koyu
        let flip = (t * (3.0 + 5.0 * pick(i, 255)) + i as f32).cos();
        let spin = pick(i, 256) * TAU + t * 1.6 * (pick(i, 257) - 0.5);
        let (a, b) = (
            dir(spin) * (3.4 + 3.6 * near),
            dir(spin + TAU / 4.0) * (2.2 + 2.6 * near) * flip,
        );
        let base = ink[(pick(i, 258) * 5.99) as usize];
        let col = veil(mix(base, Color32::BLACK, if flip > 0.0 { 0.0 } else { 0.3 }), out);
        let n = m.vertices.len() as u32;
        for q in [at + a + b, at + a - b, at - a - b, at - a + b] {
            m.colored_vertex(q, col);
        }
        m.add_triangle(n, n + 1, n + 2);
        m.add_triangle(n, n + 2, n + 3);
    }
    p.add(Shape::mesh(m));
}

// ---------------------------------------------------------------- kıvılcımlardan sayılar

/// Rakamın çizgisi: 0..1 kutusunda (y aşağı) düz parçalar ve yaylar
fn strokes(d: char) -> Vec<Vec<Vec2>> {
    let v = |x: f32, y: f32| vec2(x, y);
    // merkez, yarıçaplar, başlangıç ve bitiş açısı (derece; 0 sağ, 90 aşağı)
    let arc = |cx: f32, cy: f32, rx: f32, ry: f32, from: f32, to: f32| -> Vec<Vec2> {
        (0..=24)
            .map(|k| {
                let a = (from + (to - from) * k as f32 / 24.0).to_radians();
                v(cx + a.cos() * rx, cy + a.sin() * ry)
            })
            .collect()
    };
    let join = |mut a: Vec<Vec2>, b: Vec<Vec2>| {
        a.extend(b);
        a
    };
    match d {
        '0' => vec![arc(0.5, 0.5, 0.36, 0.5, -90.0, 270.0)],
        '1' => vec![vec![v(0.26, 0.2), v(0.54, 0.0), v(0.54, 1.0)]],
        '2' => vec![join(
            arc(0.5, 0.29, 0.34, 0.29, 190.0, 385.0),
            vec![v(0.15, 1.0), v(0.86, 1.0)],
        )],
        '3' => vec![
            arc(0.47, 0.25, 0.31, 0.25, 205.0, 450.0),
            arc(0.47, 0.74, 0.36, 0.26, -90.0, 155.0),
        ],
        '4' => vec![vec![v(0.66, 1.0), v(0.66, 0.0), v(0.1, 0.7), v(0.9, 0.7)]],
        '5' => vec![join(
            vec![v(0.8, 0.0), v(0.25, 0.0), v(0.2, 0.44)],
            arc(0.48, 0.68, 0.36, 0.32, 230.0, 510.0),
        )],
        '6' => vec![
            arc(0.5, 0.68, 0.34, 0.32, 0.0, 360.0),
            arc(0.86, 0.68, 0.70, 0.68, 180.0, 262.0),
        ],
        '7' => vec![vec![v(0.14, 0.0), v(0.87, 0.0), v(0.38, 1.0)]],
        '8' => vec![
            arc(0.5, 0.245, 0.28, 0.245, 0.0, 360.0),
            arc(0.5, 0.745, 0.35, 0.255, 0.0, 360.0),
        ],
        '9' => vec![
            arc(0.5, 0.32, 0.34, 0.32, 0.0, 360.0),
            arc(0.14, 0.32, 0.70, 0.68, 0.0, 82.0),
        ],
        _ => Vec::new(),
    }
}

/// Çizgiyi eşit aralıklı noktalara böl
fn beads(line: &[Vec2], gap: f32, aspect: f32) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = line.first().copied().into_iter().collect();
    let mut left = gap;
    for w in line.windows(2) {
        let d = w[1] - w[0];
        let len = vec2(d.x * aspect, d.y).length();
        let mut at = left;
        while at <= len {
            out.push(w[0] + d * (at / len));
            at += gap;
        }
        left = at - len;
    }
    out
}

/// Rakamın eni / boyu
const ASPECT: f32 = 0.62;

/// Sayının kıvılcımlarının yerleri: `center` ortalı, `h` boyunda
fn dots(text: &str, center: Pos2, h: f32) -> Vec<Pos2> {
    let w = h * ASPECT;
    let step = w + h * 0.17;
    let n = text.chars().count() as f32;
    let left = center.x - (n * step - h * 0.17) / 2.0;
    let mut out = Vec::new();
    for (i, d) in text.chars().enumerate() {
        let corner = pos2(left + i as f32 * step, center.y - h / 2.0);
        for line in strokes(d) {
            for q in beads(&line, 0.058, ASPECT) {
                out.push(corner + vec2(q.x * w, q.y * h));
            }
        }
    }
    out
}

/// Kıvılcımlar ortadan saçılıp sayıyı yazar, `hold` sn parlar, sonra dökülür
pub fn number(p: &Painter, text: &str, center: Pos2, h: f32, age: f32, hold: f32) {
    const FORM: f32 = 0.55;
    const DROP: f32 = 1.3;
    if !(0.0..FORM + hold + DROP).contains(&age) {
        return;
    }
    let c = Color32::from_rgb;
    let warm = [c(255, 214, 120), c(255, 132, 150), c(190, 140, 255)];
    let all = dots(text, center, h);
    let span = h * ASPECT * text.chars().count() as f32 * 1.35;
    let mut m = Mesh::default();
    for (i, goal) in all.iter().enumerate() {
        let i = i as u32;
        let t = age - 0.12 * pick(i, 270);
        let come = 1.0 - (-7.5 * t.max(0.0) / FORM).exp();
        let mut at = center + (*goal - center) * come + vec2(0.0, -26.0 * come * (1.0 - come));
        let mut a = smooth(t / 0.12);
        let fall = age - FORM - hold - 0.35 * pick(i, 271);
        if fall > 0.0 {
            at += vec2((pick(i, 272) - 0.5) * 60.0 * fall, 210.0 * fall * fall);
            a *= (1.0 - fall / (DROP - 0.35)).clamp(0.0, 1.0);
        }
        // soldan sağa altın → gül → mor
        let u = ((goal.x - center.x) / span.max(1.0) + 0.5).clamp(0.0, 1.0) * 2.0;
        let col = if u < 1.0 {
            mix(warm[0], warm[1], u)
        } else {
            mix(warm[1], warm[2], u - 1.0)
        };
        let blink = 0.78 + 0.22 * (age * (3.0 + 5.0 * pick(i, 273)) + pick(i, 274) * TAU).sin();
        let r = h * 0.030;
        soft_dot(&mut m, at, r * 3.4, light(col, 0.30 * a * blink));
        puff(
            &mut m,
            at,
            vec2(r, r),
            0.45,
            light(mix(col, Color32::WHITE, 0.45), a * blink),
        );
    }
    p.add(Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKY: Sky = Sky {
        rect: Rect {
            min: pos2(0.0, 0.0),
            max: pos2(1280.0, 800.0),
        },
        floor: 730.0,
        dark: true,
        power: 1.0,
    };

    #[test]
    fn every_kind_appears_and_bursts_inside_the_sky() {
        let mut seen: Vec<Kind> = Vec::new();
        for seed in 0..400 {
            let k = Kind::of(seed);
            if !seen.contains(&k) {
                seen.push(k);
            }
            let at = SKY.spot(seed);
            assert!(SKY.rect.contains(at) && at.y < 460.0);
            let (n, life, ..) = k.traits();
            assert!(life <= BURST_LIFE && life + 1.25 < LIFE_MAX);
            for q in 0..n {
                assert!(aim(k, q, n, seed).length() < 1.3, "{k:?} {q}");
            }
        }
        assert_eq!(seen.len(), 6);
    }

    #[test]
    fn meshes_are_sound() {
        for seed in 0..60 {
            for a in [0.0, 0.05, 0.3, 1.0, 1.8, 3.2, 9.0] {
                let mut m = Mesh::default();
                SKY.explode(&mut m, SKY.spot(seed), a, seed);
                SKY.rocket(&mut m, seed, a);
                assert!(m.is_valid());
                assert!(m.vertices.iter().all(|v| v.pos.is_finite()));
            }
        }
    }

    #[test]
    fn digits_are_written_with_evenly_spaced_sparks() {
        for d in '0'..='9' {
            let n = dots(&d.to_string(), pos2(0.0, 0.0), 100.0);
            assert!((20..90).contains(&n.len()), "{d}: {}", n.len());
            for q in &n {
                assert!(q.x.abs() < 40.0 && q.y.abs() < 52.0, "{d}: {q:?}");
            }
        }
        // dört rakam yan yana, ortalı
        let y = dots("2027", pos2(500.0, 300.0), 200.0);
        let (lo, hi) = y
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
        assert!(((lo + hi) / 2.0 - 500.0).abs() < 12.0, "{lo} {hi}");
        assert!(dots("x", pos2(0.0, 0.0), 10.0).is_empty());
    }
}
