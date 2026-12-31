//! Rust, qr.rs, karekod üretici (ISO/IEC 18004) — bayt kipi, M düzeyi hata düzeltme, 1-10. sürümler: bir bağlantı için
//! fazlasıyla yeter. Kütüphane kullanılmaz.

/// Her sürümde: toplam kod sözcüğü, blok sayısı, blok başına düzeltme sözcüğü
const SIZES: [(usize, usize, usize); 10] = [
    (26, 1, 10),
    (44, 1, 16),
    (70, 1, 26),
    (100, 2, 18),
    (134, 2, 24),
    (172, 4, 16),
    (196, 4, 18),
    (242, 4, 22),
    (292, 5, 22),
    (346, 5, 26),
];
/// Hizalama karelerinin ortaları
const ALIGN: [&[usize]; 10] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

#[derive(Clone)]
pub struct Qr {
    pub size: usize,
    dark: Vec<bool>,
    /// desenin parçası: veri ve maske dokunmaz
    fixed: Vec<bool>,
}

/// GF(256) çarpımı, x⁸+x⁴+x³+x²+1
fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0;
    while b > 0 {
        if b & 1 == 1 {
            p ^= a;
        }
        let over = a & 0x80 != 0;
        a <<= 1;
        if over {
            a ^= 0x1d;
        }
        b >>= 1;
    }
    p
}

/// Reed-Solomon düzeltme sözcükleri
fn repair(data: &[u8], n: usize) -> Vec<u8> {
    // üreteç: (x-1)(x-2)(x-4)… ; baştaki 1 yazılmaz
    let mut gen = vec![0u8; n];
    gen[n - 1] = 1;
    let mut root = 1u8;
    for _ in 0..n {
        for i in 0..n {
            gen[i] = mul(gen[i], root) ^ gen.get(i + 1).copied().unwrap_or(0);
        }
        root = mul(root, 2);
    }
    let mut rest = vec![0u8; n];
    for b in data {
        let f = b ^ rest.remove(0);
        rest.push(0);
        for (r, g) in rest.iter_mut().zip(&gen) {
            *r ^= mul(*g, f);
        }
    }
    rest
}

/// `v`nin sonuna `poly` ile kalanı ekle (biçim ve sürüm bilgisi)
fn with_check(v: u32, bits: u32, poly: u32) -> u32 {
    let mut rest = v;
    for _ in 0..bits {
        rest = (rest << 1) ^ if rest >> (bits - 1) & 1 == 1 { poly } else { 0 };
    }
    (v << bits) | (rest & ((1 << bits) - 1))
}

impl Qr {
    /// Sığmayacak kadar uzunsa None (en çok 213 bayt)
    pub fn new(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let count_bits = |v: usize| if v < 10 { 8 } else { 16 };
        let (version, room) = SIZES.iter().enumerate().find_map(|(i, (all, blocks, ecc))| {
            let room = all - blocks * ecc;
            let need = 4 + count_bits(i + 1) + bytes.len() * 8;
            (need <= room * 8).then_some((i + 1, room))
        })?;

        // kip, uzunluk, veri, bitiş, dolgu
        let mut bits: Vec<bool> = Vec::with_capacity(room * 8);
        let mut put = |v: usize, n: usize| bits.extend((0..n).rev().map(|i| v >> i & 1 == 1));
        put(4, 4);
        put(bytes.len(), count_bits(version));
        for b in bytes {
            put(*b as usize, 8);
        }
        let end = (room * 8 - bits.len()).min(4);
        bits.resize(bits.len() + end, false);
        bits.resize(bits.len().div_ceil(8) * 8, false);
        let mut data: Vec<u8> = bits
            .chunks(8)
            .map(|c| c.iter().fold(0, |v, b| v << 1 | *b as u8))
            .collect();
        for pad in [0xEC, 0x11].into_iter().cycle().take(room - data.len()) {
            data.push(pad);
        }

        let mut q = Self::frame(version);
        q.fill(&interleave(&data, version));
        // en okunaklı maske
        let best = (0..8u32).min_by_key(|m| {
            let mut t = q.clone();
            t.mask(*m);
            t.format(*m);
            t.penalty()
        })?;
        q.mask(best);
        q.format(best);
        Some(q)
    }

    pub fn at(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }

    fn set(&mut self, x: usize, y: usize, on: bool) {
        let i = y * self.size + x;
        self.dark[i] = on;
        self.fixed[i] = true;
    }

    /// Değişmeyen desenler
    fn frame(version: usize) -> Self {
        let size = version * 4 + 17;
        let mut q = Self {
            size,
            dark: vec![false; size * size],
            fixed: vec![false; size * size],
        };
        for i in 0..size {
            q.set(6, i, i % 2 == 0);
            q.set(i, 6, i % 2 == 0);
        }
        // köşe kareleri, çevrelerindeki boşlukla
        for (cx, cy) in [(3i32, 3i32), (size as i32 - 4, 3), (3, size as i32 - 4)] {
            for dy in -4..=4i32 {
                for dx in -4..=4i32 {
                    let (x, y) = (cx + dx, cy + dy);
                    if (0..size as i32).contains(&x) && (0..size as i32).contains(&y) {
                        let d = dx.abs().max(dy.abs());
                        q.set(x as usize, y as usize, d != 2 && d != 4);
                    }
                }
            }
        }
        let a = ALIGN[version - 1];
        let last = a.len().saturating_sub(1);
        for (i, cy) in a.iter().enumerate() {
            for (j, cx) in a.iter().enumerate() {
                if (i, j) == (0, 0) || (i, j) == (0, last) || (i, j) == (last, 0) {
                    continue; // köşe karesinin yeri
                }
                for y in cy - 2..=cy + 2 {
                    for x in cx - 2..=cx + 2 {
                        q.set(x, y, x.abs_diff(*cx).max(y.abs_diff(*cy)) != 1);
                    }
                }
            }
        }
        q.format(0); // yeri ayrılsın
        if version >= 7 {
            let v = with_check(version as u32, 12, 0x1F25);
            for i in 0..18 {
                let on = v >> i & 1 == 1;
                let (a, b) = (size - 11 + i % 3, i / 3);
                q.set(a, b, on);
                q.set(b, a, on);
            }
        }
        q
    }

    /// Düzeltme düzeyi (M = 0) ve maske, iki kopya
    fn format(&mut self, mask: u32) {
        let v = with_check(mask, 10, 0x537) ^ 0x5412;
        let bit = |i: usize| v >> i & 1 == 1;
        let n = self.size;
        for i in 0..8 {
            let y = if i < 6 { i } else { i + 1 };
            self.set(8, y, bit(i));
            self.set(n - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            let x = if i == 8 { 7 } else { 14 - i };
            self.set(x, 8, bit(i));
            self.set(8, n - 15 + i, bit(i));
        }
        self.set(8, n - 8, true);
    }

    /// Veriyi sağ alttan yukarı aşağı, ikişer sütun
    fn fill(&mut self, code: &[u8]) {
        let n = self.size;
        let mut i = 0;
        let mut right = n as i32 - 1;
        let mut up = true;
        while right > 0 {
            if right == 6 {
                right = 5;
            }
            for k in 0..n {
                let y = if up { n - 1 - k } else { k };
                for x in [right as usize, right as usize - 1] {
                    if !self.fixed[y * n + x] && i < code.len() * 8 {
                        self.dark[y * n + x] = code[i / 8] >> (7 - i % 8) & 1 == 1;
                        i += 1;
                    }
                }
            }
            up = !up;
            right -= 2;
        }
    }

    fn mask(&mut self, m: u32) {
        let n = self.size;
        for y in 0..n {
            for x in 0..n {
                let flip = match m {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                let i = y * n + x;
                self.dark[i] ^= flip && !self.fixed[i];
            }
        }
    }

    /// Okumayı zorlaştıran desenlerin puanı (az olan iyi)
    fn penalty(&self) -> i32 {
        let n = self.size;
        let mut score = 0;
        for swap in [false, true] {
            let at = |a: usize, b: usize| if swap { self.at(b, a) } else { self.at(a, b) };
            for b in 0..n {
                let line: Vec<bool> = (0..n).map(|a| at(a, b)).collect();
                // aynı renkten beş ve fazlası
                let mut run = 1;
                for a in 1..=n {
                    if a < n && line[a] == line[a - 1] {
                        run += 1;
                    } else {
                        if run >= 5 {
                            score += run - 2;
                        }
                        run = 1;
                    }
                }
                // köşe karesine benzeyen 1:1:3:1:1, bir yanında dört açık
                const EYE: [bool; 7] = [true, false, true, true, true, false, true];
                for a in 0..n - 6 {
                    if line[a..a + 7] == EYE {
                        let clear =
                            |from: i32| (from..from + 4).all(|i| i < 0 || i >= n as i32 || !line[i as usize]);
                        score += 40 * (clear(a as i32 - 4) as i32 + clear(a as i32 + 7) as i32);
                    }
                }
            }
        }
        for y in 1..n {
            for x in 1..n {
                let c = self.at(x, y);
                if c == self.at(x - 1, y) && c == self.at(x, y - 1) && c == self.at(x - 1, y - 1) {
                    score += 3;
                }
            }
        }
        let dark = self.dark.iter().filter(|d| **d).count() as i32;
        let all = (n * n) as i32;
        score + (dark * 20 - all * 10).abs() / all * 10
    }

    /// Tarayıcı için çizim; çevresinde dört birimlik boşlukla
    pub fn svg(&self) -> String {
        let n = self.size + 8;
        let mut path = String::new();
        for y in 0..self.size {
            for x in 0..self.size {
                if self.at(x, y) {
                    path += &format!("M{},{}h1v1h-1z", x + 4, y + 4);
                }
            }
        }
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {n} {n}\" shape-rendering=\"crispEdges\">\
             <rect width=\"{n}\" height=\"{n}\" fill=\"#fff\"/><path d=\"{path}\" fill=\"#111\"/></svg>"
        )
    }
}

/// Bloklara böl, düzeltme sözcüklerini ekle, sırayla karıştır
fn interleave(data: &[u8], version: usize) -> Vec<u8> {
    let (all, blocks, ecc) = SIZES[version - 1];
    let short = all / blocks - ecc;
    let long_from = blocks - all % blocks;
    let mut parts = Vec::with_capacity(blocks);
    let mut rest = data;
    for i in 0..blocks {
        let (d, r) = rest.split_at(short + usize::from(i >= long_from));
        parts.push((d, repair(d, ecc)));
        rest = r;
    }
    let mut out = Vec::with_capacity(all);
    for i in 0..=short {
        out.extend(parts.iter().filter_map(|p| p.0.get(i)));
    }
    for i in 0..ecc {
        out.extend(parts.iter().map(|p| p.1[i]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_math_and_known_codes() {
        assert_eq!(mul(2, 0x80), 0x1d);
        assert_eq!(mul(0x53, 1), 0x53);
        // standarttaki örnek: "01234567", 1-M (I.2)
        let data = [
            0x10, 0x20, 0x0C, 0x56, 0x61, 0x80, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11,
        ];
        let want = [0xA5, 0x24, 0xD4, 0xC1, 0xED, 0x36, 0xC7, 0x87, 0x2C, 0x55];
        assert_eq!(repair(&data, 10), want);
        // M düzeyi, maske 5 → 100000011001110; 7. sürüm → 000111110010010100
        assert_eq!(with_check(5, 10, 0x537) ^ 0x5412, 0b100_0000_1100_1110);
        assert_eq!(with_check(7, 12, 0x1F25), 0b00_0111_1100_1001_0100);
    }

    #[test]
    fn grows_with_the_text_and_has_an_end() {
        let size = |n: usize| Qr::new(&"x".repeat(n)).map(|q| q.size);
        assert_eq!(size(14), Some(21));
        assert_eq!(size(15), Some(25));
        assert_eq!(size(42), Some(29));
        assert_eq!(size(213), Some(57));
        assert_eq!(size(214), None);
        let q = Qr::new("http://192.168.1.34:47623/#abc").unwrap();
        // üç köşede de göz: dış kare, boşluk, iç kare
        for (x, y) in [(0, 0), (q.size - 7, 0), (0, q.size - 7)] {
            assert!(q.at(x, y) && !q.at(x + 1, y + 1) && q.at(x + 3, y + 3));
        }
        assert!(q.svg().starts_with("<svg") && q.svg().contains("M4,4h1"));
    }
}
