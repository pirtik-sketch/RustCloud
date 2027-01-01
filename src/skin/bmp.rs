//! Rust, skin/bmp.rs, BMP okuyucu — eski derilerdeki her türü açar: 1, 4, 8 (RLE dahil), 16, 24, 32 bit; üstten ya da
//! alttan başlayan satırlar. Yarıda kesilmiş dosyanın okunabilen kısmı kullanılır.

use eframe::egui::Color32;

/// Derideki bir resim
#[derive(Clone, Default)]
pub struct Sheet {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Color32>,
}

/// Ekran kartlarının kaldırabileceği ve bir derinin isteyebileceği en uzun kenar
const MAX_SIDE: usize = 4096;

impl Sheet {
    pub fn new(w: usize, h: usize, c: Color32) -> Self {
        let px = vec![c; w * h];
        Self { w, h, px }
    }

    pub fn at(&self, x: usize, y: usize) -> Option<Color32> {
        (x < self.w && y < self.h).then(|| self.px[y * self.w + x])
    }

    pub fn read(b: &[u8]) -> Option<Self> {
        let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize);
        let i32_at = |i: usize| Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
        if !b.starts_with(b"BM") {
            return None;
        }
        let (start, head) = (i32_at(10)?.max(0) as usize, i32_at(14)?.max(0) as usize);
        // OS/2'nin kısa başlığı
        let old = head == 12;
        let (w, h, bits, pack) = if old {
            (u16_at(18)? as i32, u16_at(20)? as i32, u16_at(24)?, 0)
        } else {
            (i32_at(18)?, i32_at(22)?, u16_at(28)?, i32_at(30)?)
        };
        let (down, w, h) = (h < 0, w.unsigned_abs() as usize, h.unsigned_abs() as usize);
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
            return None;
        }
        // renk maskeleri (16 ve 32 bit)
        let masks = match (bits, pack) {
            (_, 3) => {
                let m = |i: usize| i32_at(54 + i * 4).map(|v| v as u32);
                [m(0)?, m(1)?, m(2)?]
            }
            (16, _) => [0x7c00, 0x03e0, 0x001f],
            _ => [0x00ff_0000, 0x0000_ff00, 0x0000_00ff],
        };
        let step = if old { 3 } else { 4 };
        let used = if old {
            0
        } else {
            i32_at(46).unwrap_or(0).max(0) as usize
        };
        let colors: Vec<Color32> = if bits <= 8 {
            let n = if used == 0 { 1 << bits } else { used.min(256) };
            let from = 14 + head + if pack == 3 { 12 } else { 0 };
            (0..n)
                .map_while(|i| b.get(from + i * step..from + i * step + 3))
                .map(|c| Color32::from_rgb(c[2], c[1], c[0]))
                .collect()
        } else {
            Vec::new()
        };
        let pick = |i: usize| colors.get(i).copied().unwrap_or(Color32::BLACK);
        let data = b.get(start..).unwrap_or_default();
        let mut out = Self::new(w, h, Color32::BLACK);
        let line = |y: usize| if down { y } else { h - 1 - y };
        if (pack == 1 && bits == 8) || (pack == 2 && bits == 4) {
            out.runs(data, bits == 4, pick);
            if down {
                return Some(out);
            }
            return Some(out.upright());
        }
        let stride = (w * bits).div_ceil(32) * 4;
        for y in 0..h {
            let row = data.get(y * stride..).unwrap_or_default();
            if row.is_empty() {
                break;
            }
            for x in 0..w {
                let c = match bits {
                    1 => row.get(x / 8).map(|v| pick((v >> (7 - x % 8) & 1) as usize)),
                    4 => row
                        .get(x / 2)
                        .map(|v| pick((if x % 2 == 0 { v >> 4 } else { v & 15 }) as usize)),
                    8 => row.get(x).map(|v| pick(*v as usize)),
                    24 => row
                        .get(x * 3..x * 3 + 3)
                        .map(|v| Color32::from_rgb(v[2], v[1], v[0])),
                    16 | 32 => {
                        let n = bits / 8;
                        row.get(x * n..x * n + n).map(|v| {
                            let v = v.iter().rev().fold(0u32, |a, b| a << 8 | *b as u32);
                            let c = masks.map(|m| channel(v, m));
                            Color32::from_rgb(c[0], c[1], c[2])
                        })
                    }
                    _ => return None,
                };
                let Some(c) = c else { break };
                out.px[line(y) * w + x] = c;
            }
        }
        Some(out)
    }

    /// Satırları ters çevir
    fn upright(mut self) -> Self {
        let w = self.w;
        for y in 0..self.h / 2 {
            let (a, b) = self.px.split_at_mut((self.h - 1 - y) * w);
            a[y * w..(y + 1) * w].swap_with_slice(&mut b[..w]);
        }
        self
    }

    /// Yineleme sayısıyla sıkıştırılmış 8 ya da 4 bitlik veri (ilk satır alttaki)
    fn runs(&mut self, d: &[u8], half: bool, pick: impl Fn(usize) -> Color32) {
        let (w, h) = (self.w, self.h);
        let (mut x, mut y, mut i) = (0usize, 0usize, 0usize);
        let mut put = |x: usize, y: usize, v: usize| {
            if x < w && y < h {
                self.px[y * w + x] = pick(v);
            }
        };
        let nibble = |v: u8, k: usize| {
            if !half {
                v as usize
            } else if k % 2 == 0 {
                (v >> 4) as usize
            } else {
                (v & 15) as usize
            }
        };
        while let Some(&[n, v]) = d.get(i..i + 2).and_then(|s| <&[u8; 2]>::try_from(s).ok()) {
            i += 2;
            match (n, v) {
                (0, 0) => (x, y) = (0, y + 1),
                (0, 1) => break,
                (0, 2) => {
                    let Some(m) = d.get(i..i + 2) else { break };
                    (x, y) = (x + m[0] as usize, y + m[1] as usize);
                    i += 2;
                }
                // olduğu gibi yazılmış piksel dizisi
                (0, n) => {
                    let n = n as usize;
                    let bytes = if half { n.div_ceil(2) } else { n };
                    let Some(s) = d.get(i..i + bytes) else { break };
                    for k in 0..n {
                        put(x + k, y, nibble(s[if half { k / 2 } else { k }], k));
                    }
                    x += n;
                    i += bytes + bytes % 2;
                }
                (n, v) => {
                    for k in 0..n as usize {
                        put(x + k, y, nibble(v, k));
                    }
                    x += n as usize;
                }
            }
            if y >= h {
                break;
            }
        }
    }
}

/// Maskedeki bitleri 0–255'e yay
fn channel(v: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let max = mask >> mask.trailing_zeros();
    (((v & mask) >> mask.trailing_zeros()) as u64 * 255 / max as u64) as u8
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// 24 bitlik, alttan üste BMP yaz
    pub fn bmp24(s: &Sheet) -> Vec<u8> {
        let stride = (s.w * 3).div_ceil(4) * 4;
        let mut v = head(s.w as i32, s.h as i32, 24, 0, &[]);
        for y in (0..s.h).rev() {
            let from = v.len();
            for x in 0..s.w {
                let c = s.px[y * s.w + x];
                v.extend([c.b(), c.g(), c.r()]);
            }
            v.resize(from + stride, 0);
        }
        v
    }

    fn head(w: i32, h: i32, bits: u16, pack: u32, colors: &[[u8; 4]]) -> Vec<u8> {
        let mut v = b"BM".to_vec();
        v.extend([0; 8]);
        v.extend((54 + colors.len() as u32 * 4).to_le_bytes());
        v.extend(40u32.to_le_bytes());
        v.extend(w.to_le_bytes());
        v.extend(h.to_le_bytes());
        v.extend([1, 0]);
        v.extend(bits.to_le_bytes());
        v.extend(pack.to_le_bytes());
        v.extend([0; 12]);
        v.extend((colors.len() as u32).to_le_bytes());
        v.extend([0; 4]);
        v.extend(colors.iter().flatten());
        v
    }

    const R: Color32 = Color32::from_rgb(255, 0, 0);
    const G: Color32 = Color32::from_rgb(0, 255, 0);
    const B: Color32 = Color32::from_rgb(0, 0, 255);
    const PAL: [[u8; 4]; 3] = [[0, 0, 255, 0], [0, 255, 0, 0], [255, 0, 0, 0]];

    #[test]
    fn every_old_kind_is_read() {
        let s = Sheet {
            w: 3,
            h: 2,
            px: vec![R, G, B, B, G, R],
        };
        assert_eq!(Sheet::read(&bmp24(&s)).unwrap().px, s.px);
        // 8 bit, üstten başlayan
        let mut v = head(3, -2, 8, 0, &PAL);
        v.extend([0, 1, 2, 0, 2, 1, 0, 0]);
        assert_eq!(Sheet::read(&v).unwrap().px, s.px);
        // 4 bit
        let mut v = head(3, 2, 4, 0, &PAL);
        v.extend([0x21, 0x00, 0, 0, 0x01, 0x20, 0, 0]);
        assert_eq!(Sheet::read(&v).unwrap().px, s.px);
        // 1 bit
        let mut v = head(3, 1, 1, 0, &PAL[..2]);
        v.extend([0b0100_0000, 0, 0, 0]);
        assert_eq!(Sheet::read(&v).unwrap().px, [R, G, R]);
        // RLE8: alt satır 2×mavi… sonra satır sonu, olduğu gibi dizi
        let mut v = head(3, 2, 8, 1, &PAL);
        v.extend([1, 2, 1, 1, 1, 0, 0, 0, 0, 3, 0, 1, 2, 0, 0, 1]);
        assert_eq!(Sheet::read(&v).unwrap().px, s.px);
        // 16 bit 5-5-5
        let mut v = head(2, 1, 16, 0, &[]);
        v.extend([0x00, 0x7c, 0x1f, 0x00]);
        assert_eq!(Sheet::read(&v).unwrap().px, [R, B]);
    }

    #[test]
    fn broken_files_do_no_harm() {
        let s = Sheet::new(20, 20, R);
        let v = bmp24(&s);
        for n in 0..v.len() {
            let _ = Sheet::read(&v[..n]);
        }
        // kesik dosyanın okunan kısmı durur: alt satırlar kırmızı
        let half = Sheet::read(&v[..54 + 60 * 5]).unwrap();
        assert_eq!((half.at(0, 19), half.at(0, 0)), (Some(R), Some(Color32::BLACK)));
        assert!(Sheet::read(&head(90_000, 10, 24, 0, &[])).is_none());
        assert!(Sheet::read(b"GIF89a").is_none());
    }
}
