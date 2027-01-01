//! Rust, skin/zip.rs, deri dosyasını açar — .wsz düz bir zip'tir. Yalnızca gereken kadarı: merkez dizin, sıkıştırılmamış
//! ve deflate girdiler. Boylar baştan sınırlanır: bozuk ya da kötü niyetli dosya belleği doldurmasın.

use std::collections::HashMap;

/// Bir girdinin ve bütün arşivin açılmış boyu
const MAX_FILE: usize = 12 << 20;
const MAX_ALL: usize = 40 << 20;
const MAX_ENTRIES: usize = 2000;

/// Dosya adı (klasörsüz, küçük harf) → içeriği
pub type Files = HashMap<String, Vec<u8>>;

fn u16_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}

fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}

/// Arşivdeki dosyalar; `want`: adı işimize yarayanlar. Zip değilse None
pub fn open(b: &[u8], want: impl Fn(&str) -> bool) -> Option<Files> {
    // sondaki dizin kaydı: arkasında en çok 64 KB'lık yorum olabilir
    let end = (b.len().saturating_sub(65_557)..=b.len().checked_sub(22)?)
        .rev()
        .find(|i| b[*i..].starts_with(b"PK\x05\x06"))?;
    let n = u16_at(b, end + 10)?.min(MAX_ENTRIES);
    let mut at = u32_at(b, end + 16)?;
    let mut out = Files::new();
    let mut total = 0;
    for _ in 0..n {
        if !b.get(at..)?.starts_with(b"PK\x01\x02") {
            break;
        }
        let (flags, method) = (u16_at(b, at + 8)?, u16_at(b, at + 10)?);
        let (packed, size) = (u32_at(b, at + 20)?, u32_at(b, at + 24)?);
        let (name, extra, comment) = (u16_at(b, at + 28)?, u16_at(b, at + 30)?, u16_at(b, at + 32)?);
        let local = u32_at(b, at + 42)?;
        let path = String::from_utf8_lossy(b.get(at + 46..at + 46 + name)?).to_lowercase();
        at += 46 + name + extra + comment;
        let base = path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        // şifreli ya da çok büyük girdiler atlanır
        if !want(&base) || flags & 1 != 0 || size > MAX_FILE || total + size > MAX_ALL {
            continue;
        }
        let (Some(a), Some(z)) = (u16_at(b, local + 26), u16_at(b, local + 28)) else {
            continue;
        };
        let from = local + 30 + a + z;
        // bozuk boy yazılmışsa dosyanın sonuna kadar
        let Some(data) = b.get(from..(from + packed).min(b.len())) else {
            continue;
        };
        let body = match method {
            0 => Some(data.to_vec()),
            8 => inflate(data, MAX_FILE),
            _ => None,
        };
        if let Some(body) = body {
            total += body.len();
            out.entry(base).or_insert(body);
        }
    }
    Some(out)
}

struct Bits<'a> {
    b: &'a [u8],
    at: usize,
    hold: u32,
    have: u32,
}

impl Bits<'_> {
    fn take(&mut self, n: u32) -> Option<u32> {
        while self.have < n {
            self.hold |= (*self.b.get(self.at)? as u32) << self.have;
            self.at += 1;
            self.have += 8;
        }
        let v = self.hold & ((1u32 << n) - 1);
        self.hold >>= n;
        self.have -= n;
        Some(v)
    }
}

/// Kurallı Huffman ağacı: her uzunluktan kaç kod var ve kodların sırası
struct Tree {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Tree {
    fn new(lens: &[u8]) -> Option<Self> {
        let mut count = [0u16; 16];
        for l in lens {
            count[*l as usize] += 1;
        }
        count[0] = 0;
        let mut left = 1i32;
        for c in &count[1..] {
            left = left * 2 - *c as i32;
            if left < 0 {
                return None;
            }
        }
        let mut next = [0u16; 16];
        for i in 1..15 {
            next[i + 1] = next[i] + count[i];
        }
        let mut symbol = vec![0u16; lens.len()];
        for (s, l) in lens.iter().enumerate().filter(|(_, l)| **l > 0) {
            symbol[next[*l as usize] as usize] = s as u16;
            next[*l as usize] += 1;
        }
        Some(Self { count, symbol })
    }

    fn read(&self, b: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for c in &self.count[1..] {
            code |= b.take(1)? as i32;
            let c = *c as i32;
            if code - c < first {
                return self
                    .symbol
                    .get((index + code - first) as usize)
                    .map(|s| *s as usize);
            }
            index += c;
            first = (first + c) << 1;
            code <<= 1;
        }
        None
    }
}

const LEN_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195,
    227, 258,
];
const LEN_MORE: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
    4097, 6145, 8193, 12_289, 16_385, 24_577,
];

/// Deflate (RFC 1951). Veri yarıda kesilmişse o ana kadar açılanı verir
pub fn inflate(data: &[u8], max: usize) -> Option<Vec<u8>> {
    let mut b = Bits {
        b: data,
        at: 0,
        hold: 0,
        have: 0,
    };
    let mut out = Vec::with_capacity((data.len() * 4).min(max));
    loop {
        let Some(last) = b.take(1) else { break };
        let Some(kind) = b.take(2) else { break };
        let whole = match kind {
            0 => stored(&mut b, &mut out, max),
            1 => {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                block(&mut b, &mut out, &Tree::new(&l)?, &Tree::new(&[5u8; 30])?, max)
            }
            2 => {
                let (lit, dist) = trees(&mut b)?;
                block(&mut b, &mut out, &lit, &dist, max)
            }
            _ => return None,
        };
        if out.len() > max {
            return None;
        }
        if whole.is_none() || last == 1 {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn stored(b: &mut Bits, out: &mut Vec<u8>, max: usize) -> Option<()> {
    (b.hold, b.have) = (0, 0);
    let n = u16_at(b.b, b.at)?;
    let body = b.b.get(b.at + 4..(b.at + 4 + n).min(b.b.len()))?;
    if out.len() + n > max {
        return None;
    }
    out.extend_from_slice(body);
    b.at += 4 + n;
    (body.len() == n).then_some(())
}

fn trees(b: &mut Bits) -> Option<(Tree, Tree)> {
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let (nlit, ndist, ncode) = (
        b.take(5)? as usize + 257,
        b.take(5)? as usize + 1,
        b.take(4)? as usize + 4,
    );
    let mut lens = [0u8; 19];
    for i in &ORDER[..ncode] {
        lens[*i] = b.take(3)? as u8;
    }
    let codes = Tree::new(&lens)?;
    let mut l: Vec<u8> = Vec::with_capacity(nlit + ndist);
    while l.len() < nlit + ndist {
        let (v, n) = match codes.read(b)? {
            s @ 0..=15 => (s as u8, 1),
            16 => (*l.last()?, 3 + b.take(2)?),
            17 => (0, 3 + b.take(3)?),
            _ => (0, 11 + b.take(7)?),
        };
        l.extend(std::iter::repeat(v).take(n as usize));
    }
    Some((Tree::new(&l[..nlit])?, Tree::new(&l[nlit..nlit + ndist])?))
}

fn block(b: &mut Bits, out: &mut Vec<u8>, lit: &Tree, dist: &Tree, max: usize) -> Option<()> {
    loop {
        match lit.read(b)? {
            s @ 0..=255 => out.push(s as u8),
            256 => return Some(()),
            s => {
                let s = s - 257;
                let len = *LEN_BASE.get(s)? + b.take(LEN_MORE[s])? as usize;
                let d = dist.read(b)?;
                let far = *DIST_BASE.get(d)? + b.take((d as u32 / 2).saturating_sub(1))? as usize;
                let from = out.len().checked_sub(far)?;
                for i in from..from + len {
                    out.push(out[i]);
                }
            }
        }
        if out.len() > max {
            return None;
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Sıkıştırmadan zip yaz
    pub fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, body) in files {
            let at = out.len() as u32;
            let n = (body.len() as u32).to_le_bytes();
            out.extend(b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0\0\0\0\0");
            out.extend(n.iter().chain(&n));
            out.extend((name.len() as u16).to_le_bytes());
            out.extend([0, 0]);
            out.extend(name.as_bytes());
            out.extend(*body);
            dir.extend(b"PK\x01\x02\x14\0\x14\0\0\0\0\0\0\0\0\0\0\0\0\0");
            dir.extend(n.iter().chain(&n));
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0; 12]);
            dir.extend(at.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        let (n, size) = ((files.len() as u16).to_le_bytes(), dir.len() as u32);
        out.extend(dir);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend(n.iter().chain(&n));
        out.extend(size.to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    #[test]
    fn files_are_found_by_their_plain_names() {
        let z = pack(&[
            ("My Skin/MAIN.BMP", b"abc"),
            ("readme.txt", b"x"),
            ("a\\Text.bmp", b""),
        ]);
        let f = open(&z, |n| n.ends_with(".bmp")).unwrap();
        assert_eq!(f.get("main.bmp").map(Vec::as_slice), Some(&b"abc"[..]));
        assert!(f.contains_key("text.bmp") && !f.contains_key("readme.txt"));
        assert!(open(b"not a zip at all, sorry about that", |_| true).is_none());
        // yarıda kesilmiş dosya çökertmez
        for n in 0..z.len() {
            let _ = open(&z[..n], |_| true);
        }
    }

    #[test]
    fn deflate_is_understood() {
        // python: zlib.compressobj(9, 8, -15) — "müzik müzik müzik müzik!"
        let fixed = [
            0xcb, 0x3d, 0xbc, 0xa7, 0x2a, 0x33, 0x5b, 0x21, 0x17, 0x0b, 0xa5, 0x08, 0x00,
        ];
        assert_eq!(
            inflate(&fixed, 1000).as_deref(),
            Some("müzik müzik müzik müzik!".as_bytes())
        );
        assert!(inflate(&fixed, 10).is_none()); // sınır
                                                // kendi ağaçlarını taşıyan blok: üç harften elli tane
        let own = [
            0x3d, 0x8a, 0xc1, 0x09, 0x00, 0x30, 0x10, 0x83, 0x66, 0x55, 0xf7, 0xdf, 0xa1, 0xe4, 0x1e, 0x05,
            0xf1, 0x61, 0x82, 0xa2, 0x36, 0xc7, 0x57, 0xb9, 0xa1, 0xe3, 0x0e, 0x10, 0x8b, 0x3d,
        ];
        let mut s = 12_345u64;
        let want: Vec<u8> = (0..50)
            .map(|_| {
                s = (s * 1_103_515_245 + 12_345) & 0x7fff_ffff;
                b'a' + ((s >> 16) % 3) as u8
            })
            .collect();
        assert_eq!(inflate(&own, 1000), Some(want));
        // sıkıştırılmamış blok
        assert_eq!(
            inflate(&[1, 3, 0, 0xfc, 0xff, b'a', b'b', b'c'], 99).as_deref(),
            Some(&b"abc"[..])
        );
        assert!(inflate(&[0xff; 40], 999).is_none());
        assert!(inflate(&[], 999).is_none());
    }
}
