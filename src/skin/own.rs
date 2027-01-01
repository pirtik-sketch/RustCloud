//! Rust, skin/own.rs, uygulamanın kendi klasik derisi — resim dosyası yok, hepsi burada çizilir: koyu mor gövde, turuncu
//! ekran. Başka derilerde eksik olan parçalar da buradan gelir.

use super::{Colors, Part, Sheet};
use eframe::egui::Color32;
use std::collections::HashMap;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const TOP: Color32 = rgb(58, 51, 80);
const LOW: Color32 = rgb(30, 26, 44);
const EDGE: Color32 = rgb(104, 94, 138);
const DARK: Color32 = rgb(14, 12, 22);
const KEY: Color32 = rgb(82, 73, 110);
const KEY_LOW: Color32 = rgb(52, 45, 72);
const LCD: Color32 = rgb(12, 10, 18);
const HOT: Color32 = rgb(255, 122, 46);
const DIM: Color32 = rgb(92, 46, 34);
const INK: Color32 = rgb(226, 220, 242);
const SOFT: Color32 = rgb(146, 136, 176);

pub const VIS: [Color32; 24] = [
    LCD,
    rgb(34, 27, 44),
    rgb(255, 72, 96),
    rgb(255, 82, 82),
    rgb(255, 92, 68),
    rgb(255, 104, 56),
    rgb(255, 116, 48),
    rgb(255, 128, 44),
    rgb(255, 142, 46),
    rgb(255, 156, 52),
    rgb(255, 170, 62),
    rgb(250, 156, 92),
    rgb(238, 138, 122),
    rgb(222, 122, 150),
    rgb(200, 108, 176),
    rgb(176, 96, 196),
    rgb(150, 86, 206),
    rgb(124, 78, 206),
    rgb(255, 160, 90),
    rgb(240, 140, 90),
    rgb(220, 120, 100),
    rgb(190, 104, 130),
    rgb(160, 92, 160),
    rgb(255, 214, 170),
];

pub fn colors() -> Colors {
    Colors {
        normal: rgb(198, 186, 226),
        current: HOT,
        back: LCD,
        selected: rgb(66, 54, 104),
        vis: VIS,
    }
}

/// 5×5 harfler; en soldaki nokta 16'lık bit. Sıra yazı resmindekiyle aynı
const LETTERS: [&[[u8; 5]]; 3] = [
    &[
        [0b01100, 0b10010, 0b11110, 0b10010, 0b10010], // A
        [0b11100, 0b10010, 0b11100, 0b10010, 0b11100],
        [0b01110, 0b10000, 0b10000, 0b10000, 0b01110],
        [0b11100, 0b10010, 0b10010, 0b10010, 0b11100],
        [0b11110, 0b10000, 0b11100, 0b10000, 0b11110],
        [0b11110, 0b10000, 0b11100, 0b10000, 0b10000],
        [0b01110, 0b10000, 0b10110, 0b10010, 0b01110],
        [0b10010, 0b10010, 0b11110, 0b10010, 0b10010],
        [0b01110, 0b00100, 0b00100, 0b00100, 0b01110],
        [0b00110, 0b00010, 0b00010, 0b10010, 0b01100],
        [0b10010, 0b10100, 0b11000, 0b10100, 0b10010],
        [0b10000, 0b10000, 0b10000, 0b10000, 0b11110],
        [0b10010, 0b11110, 0b11110, 0b10010, 0b10010],
        [0b10010, 0b11010, 0b10110, 0b10010, 0b10010],
        [0b01100, 0b10010, 0b10010, 0b10010, 0b01100],
        [0b11100, 0b10010, 0b11100, 0b10000, 0b10000],
        [0b01100, 0b10010, 0b10010, 0b10100, 0b01010],
        [0b11100, 0b10010, 0b11100, 0b10100, 0b10010],
        [0b01110, 0b10000, 0b01100, 0b00010, 0b11100],
        [0b01110, 0b00100, 0b00100, 0b00100, 0b00100],
        [0b10010, 0b10010, 0b10010, 0b10010, 0b01100],
        [0b10010, 0b10010, 0b10010, 0b01100, 0b01100],
        [0b10010, 0b10010, 0b11110, 0b11110, 0b10010],
        [0b10010, 0b10010, 0b01100, 0b10010, 0b10010],
        [0b10010, 0b10010, 0b01110, 0b00010, 0b01100],
        [0b11110, 0b00010, 0b01100, 0b10000, 0b11110],
        [0b01010, 0b01010, 0b00000, 0b00000, 0b00000],
        [0b01100, 0b10110, 0b10110, 0b10000, 0b01110],
    ],
    &[
        [0b01100, 0b10110, 0b11010, 0b10010, 0b01100], // 0
        [0b00100, 0b01100, 0b00100, 0b00100, 0b01110],
        [0b11100, 0b00010, 0b01100, 0b10000, 0b11110],
        [0b11100, 0b00010, 0b01100, 0b00010, 0b11100],
        [0b10010, 0b10010, 0b11110, 0b00010, 0b00010],
        [0b11110, 0b10000, 0b11100, 0b00010, 0b11100],
        [0b01100, 0b10000, 0b11100, 0b10010, 0b01100],
        [0b11110, 0b00010, 0b00100, 0b01000, 0b01000],
        [0b01100, 0b10010, 0b01100, 0b10010, 0b01100],
        [0b01100, 0b10010, 0b01110, 0b00010, 0b01100],
        [0b00000, 0b00000, 0b00000, 0b00000, 0b10101], // …
        [0b00000, 0b00000, 0b00000, 0b00000, 0b00100],
        [0b00000, 0b00100, 0b00000, 0b00100, 0b00000],
        [0b00100, 0b01000, 0b01000, 0b01000, 0b00100],
        [0b00100, 0b00010, 0b00010, 0b00010, 0b00100],
        [0b00000, 0b00000, 0b01110, 0b00000, 0b00000],
        [0b00100, 0b00100, 0b00000, 0b00000, 0b00000],
        [0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        [0b00000, 0b00000, 0b00000, 0b00000, 0b11110],
        [0b00000, 0b00100, 0b01110, 0b00100, 0b00000],
        [0b10000, 0b01000, 0b00100, 0b00010, 0b00010],
        [0b00010, 0b00010, 0b00100, 0b01000, 0b10000],
        [0b01100, 0b01000, 0b01000, 0b01000, 0b01100],
        [0b00110, 0b00010, 0b00010, 0b00010, 0b00110],
        [0b00100, 0b01010, 0b00000, 0b00000, 0b00000],
        [0b01100, 0b10000, 0b01010, 0b10100, 0b01010],
        [0b10010, 0b00010, 0b00100, 0b01000, 0b10010],
        [0b00000, 0b00000, 0b00000, 0b00100, 0b01000],
        [0b00000, 0b01110, 0b00000, 0b01110, 0b00000],
        [0b01110, 0b11000, 0b01100, 0b00110, 0b11100],
        [0b01010, 0b11111, 0b01010, 0b11111, 0b01010],
    ],
    &[
        [0b00100, 0b01100, 0b10010, 0b11110, 0b10010], // Å
        [0b10010, 0b01100, 0b10010, 0b10010, 0b01100],
        [0b10010, 0b01100, 0b10010, 0b11110, 0b10010],
        [0b11100, 0b00010, 0b00100, 0b00000, 0b00100],
        [0b00000, 0b01010, 0b00100, 0b01010, 0b00000],
    ],
];

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    crate::theme::mix(a, b, t)
}

impl Sheet {
    fn dot(&mut self, x: usize, y: usize, c: Color32) {
        if x < self.w && y < self.h {
            self.px[y * self.w + x] = c;
        }
    }

    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: Color32) {
        for j in y..y + h {
            for i in x..x + w {
                self.dot(i, j, c);
            }
        }
    }

    /// Yukarıdan aşağı geçiş
    fn fade(&mut self, x: usize, y: usize, w: usize, h: usize, a: Color32, b: Color32) {
        for j in 0..h {
            let c = mix(a, b, j as f32 / (h.max(2) - 1) as f32);
            self.fill(x, y + j, w, 1, c);
        }
    }

    /// Kabartma (ya da basılmış) kenar
    fn rim(&mut self, x: usize, y: usize, w: usize, h: usize, light: Color32, dark: Color32) {
        self.fill(x, y, w, 1, light);
        self.fill(x, y, 1, h, light);
        self.fill(x, y + h - 1, w, 1, dark);
        self.fill(x + w - 1, y, 1, h, dark);
    }

    fn key(&mut self, x: usize, y: usize, w: usize, h: usize, held: bool) {
        if held {
            self.fade(x, y, w, h, LOW, KEY_LOW);
            self.rim(x, y, w, h, DARK, KEY);
        } else {
            self.fade(x, y, w, h, KEY, KEY_LOW);
            self.rim(x, y, w, h, EDGE, DARK);
        }
    }

    /// Ekran gibi içeri gömülü kutu
    fn well(&mut self, x: usize, y: usize, w: usize, h: usize) {
        self.fill(x, y, w, h, LCD);
        self.rim(x, y, w, h, DARK, EDGE);
    }

    fn write(&mut self, x: usize, y: usize, text: &str, c: Color32) {
        for (i, ch) in text.chars().enumerate() {
            let Some(g) = super::glyph(ch).filter(|g| *g != super::BLANK) else {
                continue;
            };
            for (j, row) in LETTERS[g.y / 6][g.x / 5].iter().enumerate() {
                for k in (0..5).filter(|k| row >> (4 - k) & 1 == 1) {
                    self.dot(x + i * 5 + k, y + j, c);
                }
            }
        }
    }

    /// `h` satırlık üçgen; `right`: ucu sağda
    fn arrow(&mut self, x: usize, y: usize, h: usize, right: bool, c: Color32) {
        let wide = h.div_ceil(2);
        for j in 0..h {
            let n = j.min(h - 1 - j) + 1;
            let from = if right { x } else { x + wide - n };
            self.fill(from, y + j, n, 1, c);
        }
    }

    /// Uygulamanın işareti: altı çubuk
    fn mark(&mut self, x: usize, y: usize, h: usize, c: Color32) {
        for (i, f) in [3, 6, 8, 10, 7, 5].into_iter().enumerate() {
            let n = (h * f).div_ceil(10);
            self.fill(x + i * 2, y + h - n, 1, n, c);
        }
    }

    /// Pencere başlığı; düğmelerin resmi de üstündedir
    fn caption(&mut self, x: usize, y: usize, text: &str, on: bool, menu: bool) {
        let (a, b) = if on { (TOP, LOW) } else { (KEY_LOW, LOW) };
        self.fade(x, y, 275, 14, a, b);
        self.rim(x, y, 275, 14, EDGE, DARK);
        let w = text.chars().count() * 5;
        let mid = x + (275 - w) / 2;
        let line = if on { HOT } else { KEY };
        let from = if menu { x + 20 } else { x + 8 };
        for j in [5, 8] {
            self.fill(from, y + j, mid - 6 - from, 1, mix(line, LOW, 0.35));
            self.fill(mid + w + 5, y + j, x + 238 - mid - w - 5, 1, mix(line, LOW, 0.35));
        }
        self.write(mid, y + 5, text, if on { INK } else { SOFT });
        if menu {
            self.small(x + 6, y + 3, 0, false);
            self.small(x + 244, y + 3, 1, false);
        }
        self.small(x + 254, y + 3, 2, false);
        self.small(x + 264, y + 3, 3, false);
    }

    /// Başlıktaki 9×9 düğme: menü, küçült, köşe, kapat
    fn small(&mut self, x: usize, y: usize, kind: u8, held: bool) {
        self.key(x, y, 9, 9, held);
        let c = if held { HOT } else { INK };
        match kind {
            0 => self.mark(x + 2, y + 2, 5, c),
            1 => self.fill(x + 2, y + 6, 5, 1, c),
            2 => {
                self.fill(x + 2, y + 2, 5, 2, c);
                self.fill(x + 2, y + 6, 5, 1, c);
            }
            _ => {
                for k in 0..5 {
                    self.dot(x + 2 + k, y + 2 + k, c);
                    self.dot(x + 6 - k, y + 2 + k, c);
                }
            }
        }
    }
}

fn main() -> Sheet {
    let mut s = Sheet::new(275, 116, LOW);
    s.fade(0, 0, 275, 116, TOP, LOW);
    s.rim(0, 0, 275, 116, EDGE, DARK);
    // solda saat ve spektrum, sağda ad ve bilgiler
    s.well(8, 20, 95, 47);
    for y in (44..59).step_by(4) {
        for x in (24..100).step_by(4) {
            s.dot(x, y, VIS[1]);
        }
    }
    s.fill(72, 30, 2, 2, HOT);
    s.fill(72, 35, 2, 2, HOT);
    s.well(108, 24, 160, 12);
    s.well(108, 40, 21, 12);
    s.write(131, 43, "KBPS", SOFT);
    s.well(153, 40, 16, 12);
    s.write(171, 43, "KHZ", SOFT);
    s.mark(254, 92, 12, HOT);
    // alt düğmelerin yuvası
    s.fill(14, 86, 146, 1, DARK);
    s.fill(14, 107, 146, 1, mix(KEY, LOW, 0.4));
    s
}

fn buttons() -> Sheet {
    let mut s = Sheet::new(136, 36, LOW);
    for held in [false, true] {
        let c = if held { HOT } else { INK };
        let y = if held { 18 } else { 0 };
        for (k, w) in [23, 23, 23, 23, 22].into_iter().enumerate() {
            s.key(k * 23, y, w, 18, held);
        }
        let y = y + 5 + usize::from(held);
        s.fill(7, y, 2, 7, c);
        s.arrow(10, y, 7, false, c);
        s.arrow(33, y - 1, 9, true, if held { c } else { HOT });
        s.fill(54, y, 2, 7, c);
        s.fill(58, y, 2, 7, c);
        s.fill(77, y, 7, 7, c);
        s.arrow(98, y, 7, true, c);
        s.fill(103, y, 2, 7, c);
        let y = if held { 16 } else { 0 };
        s.key(114, y, 22, 16, held);
        // tam pencereye dön: büyüyen çerçeve
        let y = y + 4 + usize::from(held);
        s.rim(120, y, 10, 8, c, c);
        s.fill(120, y, 10, 2, c);
    }
    s
}

fn title() -> Sheet {
    let mut s = Sheet::new(344, 87, LOW);
    s.caption(27, 0, "RUSTCLOUD", true, true);
    s.caption(27, 15, "RUSTCLOUD", false, true);
    for (x, y, kind, held) in [
        (0, 0, 0, false),
        (0, 9, 0, true),
        (9, 0, 1, false),
        (9, 9, 1, true),
        (18, 0, 3, false),
        (18, 9, 3, true),
        (0, 18, 2, false),
        (9, 18, 2, true),
    ] {
        s.small(x, y, kind, held);
    }
    // soldaki harf sütunu
    for x in [304, 312] {
        s.fill(x, 0, 8, 43, LCD);
        for (c, y) in [("O", 5), ("A", 13), ("I", 20), ("D", 27), ("V", 35)] {
            s.write(x + 2, y, c, if x == 304 { SOFT } else { KEY_LOW });
        }
    }
    for (x, y, h, c) in [
        (304, 47, 8, "O"),
        (312, 55, 7, "A"),
        (320, 62, 7, "I"),
        (328, 69, 8, "D"),
        (336, 77, 7, "V"),
    ] {
        s.fill(x, y, 8, h, LCD);
        s.write(x + 2, y + 2, c, HOT);
    }
    s
}

fn toggles() -> Sheet {
    let mut s = Sheet::new(92, 85, LOW);
    for (k, (on, held)) in [(false, false), (false, true), (true, false), (true, true)]
        .into_iter()
        .enumerate()
    {
        let y = k * 15;
        let c = if on { HOT } else { SOFT };
        s.key(0, y, 28, 15, held);
        s.key(28, y, 47, 15, held);
        let y = y + 5 + usize::from(held);
        // dönen ok ve çapraz oklar
        s.rim(6, y, 15, 5, c, c);
        s.fill(12, y, 4, 1, if held { LOW } else { KEY });
        s.arrow(13, y - 1, 3, true, c);
        s.write(28 + 6, y, t!("KARIŞIK", "SHUFFLE"), c);
    }
    for (x, name) in [(0, "EQ"), (23, "PL")] {
        for (dx, held) in [(0, false), (46, true)] {
            for (y, on) in [(61, false), (73, true)] {
                s.key(x + dx, y, 23, 12, held);
                s.fill(x + dx + 4, y + 4, 2, 4, if on { HOT } else { DARK });
                s.write(x + dx + 9, y + 4, name, if on { INK } else { SOFT });
            }
        }
    }
    s
}

fn seek() -> Sheet {
    let mut s = Sheet::new(307, 10, LOW);
    s.well(0, 2, 248, 6);
    for x in (4..246).step_by(6) {
        s.fill(x, 4, 1, 2, VIS[1]);
    }
    for (x, held) in [(248, false), (278, true)] {
        s.key(x, 0, 29, 10, held);
        for k in 0..3 {
            s.fill(x + 11 + k * 3, 3, 1, 4, if held { HOT } else { INK });
        }
    }
    s
}

/// Ses ve denge: 28 basamak, altta tutamaklar
fn slider(wide: usize, x0: usize, lit: impl Fn(usize, f32) -> bool) -> Sheet {
    let mut s = Sheet::new(68, 433, LOW);
    for k in 0..28 {
        let y = k * 15;
        s.fade(0, y, 68, 15, mix(TOP, LOW, 0.5), mix(TOP, LOW, 0.62));
        s.well(x0, y + 4, wide, 5);
        for i in 0..wide - 2 {
            let f = i as f32 / (wide - 3) as f32;
            if lit(k, f) {
                let c = mix(rgb(176, 96, 196), HOT, k as f32 / 27.0);
                s.fill(x0 + 1 + i, y + 5, 1, 3, c);
            }
        }
    }
    for (x, held) in [(15, false), (0, true)] {
        s.key(x, 422, 14, 11, held);
        s.fill(x + 6, 425, 2, 5, if held { HOT } else { INK });
    }
    s
}

fn stereo() -> Sheet {
    let mut s = Sheet::new(56, 24, LOW);
    for (y, c) in [(0, HOT), (12, KEY)] {
        s.fade(0, y, 56, 12, mix(TOP, LOW, 0.34), mix(TOP, LOW, 0.44));
        s.write(0, y + 4, "STEREO", c);
        s.write(29 + 4, y + 4, "MONO", c);
    }
    s
}

fn status() -> Sheet {
    let mut s = Sheet::new(42, 9, LCD);
    s.arrow(2, 1, 7, true, HOT);
    s.fill(10, 1, 2, 7, HOT);
    s.fill(14, 1, 2, 7, HOT);
    s.fill(19, 1, 7, 7, DIM);
    s.fill(39, 0, 3, 9, HOT);
    s
}

/// Saat rakamları: yazı harflerinin iki katı; sönük hâlleri arkada görünür
fn digits(extra: bool) -> Sheet {
    const TALL: [usize; 5] = [3, 2, 3, 2, 3];
    let mut s = Sheet::new(if extra { 108 } else { 99 }, 13, LCD);
    let mut put = |cell: usize, g: &[u8; 5], c: Color32| {
        let mut y = 0;
        for (row, h) in g.iter().zip(TALL) {
            for k in (0..4).filter(|k| row >> (4 - k) & 1 == 1) {
                s.fill(cell * 9 + k * 2, y, 2, h, c);
            }
            y += h;
        }
    };
    let ghost = mix(LCD, DIM, 0.34);
    for d in 0..10 {
        put(d, &LETTERS[1][8], ghost);
        // sıfırın içindeki çizgi küçük yazıda ayırır, burada gerekmez
        put(d, if d == 0 { &LETTERS[0][14] } else { &LETTERS[1][d] }, HOT);
    }
    put(10, &LETTERS[1][8], ghost);
    if extra {
        put(11, &[0, 0, 0b11110, 0, 0], HOT);
    }
    s
}

fn text() -> Sheet {
    let mut s = Sheet::new(155, 18, LCD);
    for (y, row) in LETTERS.iter().enumerate() {
        for (x, g) in row.iter().enumerate() {
            for (j, bits) in g.iter().enumerate() {
                for k in (0..5).filter(|k| bits >> (4 - k) & 1 == 1) {
                    s.dot(x * 5 + k, y * 6 + j, HOT);
                }
            }
        }
    }
    s
}

fn list() -> Sheet {
    let mut s = Sheet::new(280, 186, LOW);
    for (y, on) in [(0, true), (21, false)] {
        let (a, b) = if on { (TOP, LOW) } else { (KEY_LOW, LOW) };
        for (x, w) in [(0, 25), (26, 100), (127, 25), (153, 25)] {
            s.fade(x, y, w, 20, a, b);
            s.fill(x, y, w, 1, EDGE);
            s.fill(x, y + 19, w, 1, DARK);
        }
        let line = mix(if on { HOT } else { KEY }, LOW, 0.35);
        for j in [6, 9] {
            s.fill(6, y + j, 19, 1, line);
            s.fill(26, y + j, 24, 1, line);
            s.fill(102, y + j, 24, 1, line);
            s.fill(127, y + j, 25, 1, line);
        }
        let name = t!("SIRADAKİ", "  QUEUE ");
        s.write(26 + 30, y + 6, name, if on { INK } else { SOFT });
        s.fill(0, y, 1, 20, EDGE);
        s.fill(177, y, 1, 20, DARK);
        s.small(153 + 4, y + 3, 2, false);
        s.small(153 + 14, y + 3, 3, false);
    }
    // yanlar
    s.fill(0, 42, 12, 29, mix(TOP, LOW, 0.7));
    s.fill(0, 42, 1, 29, EDGE);
    s.fill(11, 42, 1, 29, DARK);
    s.fill(31, 42, 20, 29, mix(TOP, LOW, 0.7));
    s.fill(31, 42, 1, 29, EDGE);
    s.fill(36, 42, 8, 29, LCD);
    s.fill(50, 42, 1, 29, DARK);
    s.small(52, 42, 3, true);
    s.small(62, 42, 2, true);
    for (x, held) in [(52, false), (61, true)] {
        s.key(x, 53, 8, 18, held);
        for k in 0..3 {
            s.fill(x + 2, 59 + k * 2, 4, 1, if held { HOT } else { INK });
        }
    }
    // alt: solda listenin düğmeleri, sağda süre ve küçük çalma düğmeleri
    for (x, w) in [(0, 125), (126, 150)] {
        s.fade(x, 72, w, 38, mix(TOP, LOW, 0.5), LOW);
        s.fill(x, 72, w, 1, EDGE);
        s.fill(x, 109, w, 1, DARK);
    }
    s.fade(179, 0, 25, 38, mix(TOP, LOW, 0.5), LOW);
    s.fill(179, 0, 25, 1, EDGE);
    s.fill(179, 37, 25, 1, DARK);
    s.fade(205, 0, 75, 38, mix(TOP, LOW, 0.5), LOW);
    s.fill(0, 72, 1, 38, EDGE);
    for (x, name) in [(14, "+"), (43, "-"), (72, ""), (101, "")] {
        s.key(x - 3, 72 + 10, 26, 18, false);
        let w = name.chars().count() * 5;
        s.write(x - 3 + (26 - w) / 2 + 1, 72 + 17, name, INK);
    }
    // çalana git: çizgilerin arasında ok; karıştır: çapraz iki yol
    s.fill(77, 86, 12, 1, SOFT);
    s.fill(77, 95, 12, 1, SOFT);
    s.arrow(80, 88, 6, true, HOT);
    for k in 0..6 {
        s.dot(108 + k, 88 + k, INK);
        s.dot(108 + k, 93 - k, INK);
    }
    for y in [88, 93] {
        s.fill(105, y, 3, 1, INK);
        s.fill(114, y, 3, 1, INK);
        s.dot(115, y - 1, INK);
        s.dot(115, y + 1, INK);
    }
    s.well(126 + 4, 72 + 7, 88, 11);
    s.well(126 + 61, 72 + 20, 31, 11);
    for (k, right) in [(0, false), (1, true), (4, true)] {
        s.arrow(126 + 5 + k * 10, 72 + 23, 5, right, INK);
    }
    s.fill(126 + 4, 72 + 23, 1, 5, INK);
    s.fill(126 + 48, 72 + 23, 1, 5, INK);
    s.fill(126 + 24, 72 + 23, 1, 5, INK);
    s.fill(126 + 27, 72 + 23, 1, 5, INK);
    s.fill(126 + 34, 72 + 23, 5, 5, INK);
    s.key(126 + 102, 72 + 10, 26, 18, false);
    s.write(126 + 105, 72 + 17, "LIST", INK);
    s.fill(126 + 149, 72, 1, 38, DARK);
    for k in 0..3 {
        for j in 0..=k {
            s.fill(126 + 145 - j * 3, 72 + 27 + k * 3, 2, 2, EDGE);
        }
    }
    s
}

fn eq() -> Sheet {
    let mut s = Sheet::new(275, 315, LOW);
    s.fade(0, 0, 275, 116, TOP, LOW);
    s.rim(0, 0, 275, 116, EDGE, DARK);
    s.write(42, 42, "+12", SOFT);
    s.write(42, 67, " 0", SOFT);
    s.write(42, 93, "-12", SOFT);
    s.write(18, 105, "PRE", SOFT);
    for (i, name) in crate::eq::BAND_LABELS.iter().enumerate() {
        let w = name.len() * 5;
        s.write(78 + i * 18 + 8 - (w / 2).min(8), 105, name, SOFT);
    }
    s.small(0, 116, 3, false);
    s.small(0, 125, 3, true);
    let name = t!("EKOLAYZER", "EQUALIZER");
    s.caption(0, 134, name, true, false);
    s.caption(0, 149, name, false, false);
    for (x, on, held) in [
        (10, false, false),
        (69, true, false),
        (128, false, true),
        (187, true, true),
    ] {
        for (dx, w, name) in [(0, 26, "ON"), (26, 32, "AUTO")] {
            s.key(x + dx, 119, w, 12, held);
            s.fill(x + dx + 3, 123, 2, 4, if on { HOT } else { DARK });
            s.write(x + dx + 8, 123, name, if on { INK } else { SOFT });
        }
    }
    for (y, held) in [(164, false), (176, true)] {
        s.key(224, y, 44, 12, held);
        s.write(224 + 5, y + 4, "PRESETS", if held { HOT } else { INK });
        s.key(0, y, 11, 11, held);
        s.fill(3, y + 5, 5, 1, if held { HOT } else { INK });
    }
    // 28 basamaklı sürgü yatakları
    for k in 0..28 {
        let (x, y) = (13 + k % 14 * 15, 164 + k / 14 * 65);
        s.fade(x, y, 14, 63, mix(TOP, LOW, 0.33), mix(TOP, LOW, 0.87));
        s.well(x + 4, y, 6, 63);
        let c = mix(rgb(150, 86, 206), HOT, k as f32 / 27.0);
        // ortadan o yana doğru dolar
        let (mid, tip) = (31, 61 - (k * 59 / 27).min(59));
        let (a, b) = (mid.min(tip), mid.max(tip));
        s.fill(x + 6, y + a, 2, b - a + 1, c);
    }
    s.fill(0, 294, 113, 19, LCD);
    for x in (0..113).step_by(8) {
        s.fill(x, 303, 4, 1, VIS[1]);
    }
    for j in 0..19 {
        let c = mix(HOT, rgb(150, 86, 206), j as f32 / 18.0);
        s.dot(115, 294 + j, c);
    }
    s.fill(0, 314, 113, 1, KEY);
    s
}

pub fn sheets() -> HashMap<Part, Sheet> {
    let level = |k: usize, f: f32| f <= k as f32 / 27.0 && k > 0;
    // denge: ortadan iki yana
    let off = |k: usize, f: f32| ((f - 0.24) * 1.9 - 0.5).abs() <= k as f32 / 54.0 + 0.02;
    HashMap::from([
        (Part::Main, main()),
        (Part::Buttons, buttons()),
        (Part::Title, title()),
        (Part::Toggles, toggles()),
        (Part::Seek, seek()),
        (Part::Volume, slider(68, 0, level)),
        (Part::Balance, slider(38, 9, off)),
        (Part::Stereo, stereo()),
        (Part::Status, status()),
        (Part::Digits, digits(false)),
        (Part::DigitsEx, digits(true)),
        (Part::Text, text()),
        (Part::List, list()),
        (Part::Eq, eq()),
    ])
}
