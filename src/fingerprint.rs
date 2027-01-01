//! Rust, fingerprint.rs, sesin parmak izi — 16 kHz mono kayıttaki belirgin tepeler (hangi anda, hangi frekansta, ne kadar
//! güçlü). Ses değil yalnızca bu nokta bulutu gönderilir; ondan müziğin kendisi geri çıkarılamaz. Biçimi tanıma
//! hizmetinin beklediği ikili düzendir.

use std::f32::consts::PI;

pub const RATE: u32 = 16_000;
/// Çözümleme penceresi ve adımı, örnek
const WIN: usize = 2048;
const HOP: usize = 128;
const BINS: usize = WIN / 2 + 1;
/// Bir tepe bulunmadan önce görülmesi gereken pencere sayısı; tepe ortadakinde aranır
const LATE: usize = 46;
/// Bundan zayıf tepeler sayılmaz
const FLOOR: f32 = 1.0 / 64.0;
/// Frekans bantları, Hz
const BANDS: [std::ops::Range<f32>; 4] = [250.0..520.0, 520.0..1450.0, 1450.0..3500.0, 3500.0..5500.0];

#[derive(Clone, Copy, PartialEq, Debug)]
struct Peak {
    /// kaçıncı pencere
    at: u32,
    /// logaritmik güç
    power: u16,
    /// 1/64 kova duyarlılığında frekans
    bin: u16,
}

/// Parmak izi: bantlara göre tepeler
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Print {
    bands: [Vec<Peak>; 4],
    samples: u32,
}

/// Gerçek girişli FFT'nin güç tayfı; döndürme çarpanları bir kez hesaplanır
struct Spectrum {
    window: Vec<f32>,
    /// e^(-2πik/N)
    turn: Vec<(f32, f32)>,
    swap: Vec<usize>,
}

impl Spectrum {
    fn new() -> Self {
        // iki ucundaki sıfırlar atılmış, WIN + 2 uzunlukta Hann
        let window = (1..=WIN)
            .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / (WIN + 1) as f32).cos())
            .collect();
        let turn = (0..WIN / 2)
            .map(|k| {
                let a = -2.0 * std::f64::consts::PI * k as f64 / WIN as f64;
                (a.cos() as f32, a.sin() as f32)
            })
            .collect();
        let bits = WIN.trailing_zeros();
        Self {
            window,
            turn,
            swap: (0..WIN)
                .map(|i| i.reverse_bits() >> (usize::BITS - bits))
                .collect(),
        }
    }

    /// `x`: 16 bitlik ölçekte örnekler
    fn power(&self, x: impl Iterator<Item = f32>) -> Vec<f32> {
        let mut re = vec![0.0f32; WIN];
        let mut im = vec![0.0f32; WIN];
        for ((v, w), at) in x.zip(&self.window).zip(&self.swap) {
            re[*at] = v * w;
        }
        let mut len = 2;
        while len <= WIN {
            let (half, step) = (len / 2, WIN / len);
            for start in (0..WIN).step_by(len) {
                for k in 0..half {
                    let (c, s) = self.turn[k * step];
                    let (a, b) = (start + k, start + k + half);
                    let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
        (0..BINS)
            .map(|k| ((re[k] * re[k] + im[k] * im[k]) / (1 << 17) as f32).max(1e-10))
            .collect()
    }
}

/// Güçten kayıttaki 16 bitlik logaritmik ölçeğe
fn level(power: f32) -> f32 {
    power.max(FLOOR).ln() * 1477.3 + 6144.0
}

/// Kaydın tamamından parmak izi; `pcm` -1..1
pub fn of(pcm: &[f32]) -> Print {
    let fft = Spectrum::new();
    let mut print = Print {
        samples: pcm.len() as u32,
        ..Print::default()
    };
    let count = pcm.len() / HOP;
    // her pencerenin gücü; `wide`: komşu kovalara ve önceki pencerelere yayılmış hâli
    let mut plain: Vec<Vec<f32>> = Vec::with_capacity(count);
    let mut wide: Vec<Vec<f32>> = Vec::with_capacity(count);
    for n in 0..count {
        let end = (n + 1) * HOP;
        // baştaki pencerelerin eksik kısmı sessizliktir
        let pad = WIN.saturating_sub(end);
        let from = end.saturating_sub(WIN);
        let x = std::iter::repeat(0.0).take(pad).chain(
            pcm[from..end]
                .iter()
                .map(|v| (v.clamp(-1.0, 1.0) * 32_767.0).round()),
        );
        let p = fft.power(x);
        let mut w = p.clone();
        for k in 0..BINS - 2 {
            w[k] = p[k].max(p[k + 1]).max(p[k + 2]);
        }
        // 1, 3 ve 6 pencere öncesine de yayılır: tepe, az sonra gelen daha güçlü sesin yanında sayılmaz
        for back in [1usize, 3, 6] {
            if let Some(old) = n.checked_sub(back).and_then(|i| wide.get_mut(i)) {
                for (o, v) in old.iter_mut().zip(&w) {
                    *o = o.max(*v);
                }
            }
        }
        plain.push(p);
        wide.push(w);
        if n + 1 >= LATE {
            peaks(&plain, &wide, n + 1, &mut print);
        }
    }
    print
}

/// `seen` pencere görüldükten sonra LATE geridekinin tepeleri
fn peaks(plain: &[Vec<f32>], wide: &[Vec<f32>], seen: usize, out: &mut Print) {
    let at = seen - LATE;
    let now = &plain[at];
    let none = vec![0.0; BINS];
    let near = |back: usize| seen.checked_sub(back).map_or(&none, |i| &wide[i]);
    let before = near(49);
    for k in 10..1015 {
        let v = now[k];
        if v < FLOOR || v < before[k - 1] {
            continue;
        }
        let around = [-10isize, -7, -4, -3, 1, 2, 5, 8]
            .iter()
            .map(|d| before[(k as isize + d) as usize])
            .fold(0.0f32, f32::max);
        if v <= around {
            continue;
        }
        // daha uzaktaki pencereler: 53 ve 45 geri; 256'lık halkada ileri düşenler daha eskidir
        let far = [53usize, 45]
            .into_iter()
            .chain((165..201).step_by(7).map(|o| 256 - o))
            .chain((214..250).step_by(7).map(|o| 256 - o))
            .map(|back| near(back)[k - 1])
            .fold(around, f32::max);
        if v <= far {
            continue;
        }
        let (mid, low, high) = (level(v), level(now[k - 1]), level(now[k + 1]));
        // tepe iki kovanın arasında olabilir: parabolle yerini bul
        let bend = mid * 2.0 - low - high;
        let shift = if bend > 0.0 {
            (high - low) * 32.0 / bend
        } else {
            0.0
        };
        let bin = k as f32 * 64.0 + shift;
        let hz = bin * (RATE as f32 / 2.0 / 1024.0 / 64.0);
        if let Some(b) = BANDS.iter().position(|b| b.contains(&hz)) {
            out.bands[b].push(Peak {
                at: at as u32,
                power: mid as u16,
                bin: bin as u16,
            });
        }
    }
}

impl Print {
    pub fn peaks(&self) -> usize {
        self.bands.iter().map(Vec::len).sum()
    }

    pub fn millis(&self) -> u64 {
        self.samples as u64 * 1000 / RATE as u64
    }

    fn bytes(&self) -> Vec<u8> {
        let mut body = Vec::new();
        for (i, list) in self.bands.iter().enumerate().filter(|b| !b.1.is_empty()) {
            let mut v = Vec::with_capacity(list.len() * 5);
            let mut at = 0;
            for p in list {
                if p.at - at >= 255 {
                    v.push(0xff);
                    v.extend(p.at.to_le_bytes());
                    at = p.at;
                }
                v.push((p.at - at) as u8);
                v.extend(p.power.to_le_bytes());
                v.extend(p.bin.to_le_bytes());
                at = p.at;
            }
            body.extend((0x6003_0040u32 + i as u32).to_le_bytes());
            body.extend((v.len() as u32).to_le_bytes());
            v.resize(v.len().next_multiple_of(4), 0);
            body.extend(v);
        }
        let size = body.len() as u32 + 8;
        let head = [
            0xcafe_2580,
            0, // sağlama, sonra
            size,
            0x9411_9c00,
            0,
            0,
            0,
            3 << 27, // 16 kHz
            0,
            0,
            (self.samples as f32 + RATE as f32 * 0.24) as u32,
            (15 << 19) + 0x40000,
            0x4000_0000,
            size,
        ];
        let mut out: Vec<u8> = head.iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
        out.extend(body);
        let sum = crc32(&out[8..]);
        out[4..8].copy_from_slice(&sum.to_le_bytes());
        out
    }

    /// Gönderilen biçim
    pub fn uri(&self) -> String {
        format!("data:audio/vnd.shazam.sig;base64,{}", base64(&self.bytes()))
    }
}

fn crc32(b: &[u8]) -> u32 {
    let mut c = !0u32;
    for x in b {
        c ^= *x as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg());
        }
    }
    !c
}

pub fn base64(b: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            out.push(if k <= c.len() {
                ABC[(n >> (18 - 6 * k) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

/// Herhangi bir hızdaki mono sesi 16 kHz'e indirir; 8 kHz'in üstü süzülür
pub fn to_16k(x: &[f32], rate: u32) -> Vec<f32> {
    if rate == RATE || x.is_empty() || rate == 0 {
        return x.to_vec();
    }
    let step = rate as f64 / RATE as f64;
    // kesim: iki hızdan küçüğünün yarısının biraz altı
    let cut = (0.46 / step.max(1.0)) as f32;
    let half = (16.0 * step.max(1.0)).ceil() as isize;
    let n = (x.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let t = i as f64 * step;
            let mid = t as isize;
            let mut v = 0.0;
            for k in mid - half + 1..=mid + half {
                let Some(s) = usize::try_from(k).ok().and_then(|k| x.get(k)) else {
                    continue;
                };
                let d = (k as f64 - t) as f32;
                let a = 2.0 * PI * cut * d;
                let sinc = if a.abs() < 1e-5 { 1.0 } else { a.sin() / a };
                let w = 0.5 + 0.5 * (PI * d / (half as f32 + 1.0)).cos();
                v += s * 2.0 * cut * sinc * w;
            }
            v
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::next_rand;

    fn tone(hz: f32, secs: f32, rate: u32) -> Vec<f32> {
        (0..(secs * rate as f32) as usize)
            .map(|i| 0.4 * (2.0 * PI * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn checksums_and_text() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn peaks_sit_at_the_right_frequency() {
        // vuruşlu iki ses: 440 ve 2000 Hz
        let mut x = vec![0.0; 16_000 * 4];
        let (a, b) = (tone(440.0, 4.0, RATE), tone(2000.0, 4.0, RATE));
        for i in 0..x.len() {
            let beat = (i % 8000) as f32 / 8000.0;
            x[i] = (a[i] + 0.5 * b[i]) * (-beat * 6.0).exp();
        }
        let p = of(&x);
        assert_eq!(p.millis(), 4000);
        let hz = |p: &Peak| p.bin as f32 * (RATE as f32 / 2.0 / 1024.0 / 64.0);
        assert!(p.bands[0].iter().any(|p| (hz(p) - 440.0).abs() < 4.0), "{p:?}");
        assert!(p.bands[2].iter().any(|p| (hz(p) - 2000.0).abs() < 4.0));
        // anlar sırayla gider
        assert!(p.bands.iter().all(|b| b.windows(2).all(|w| w[0].at <= w[1].at)));
        let b = p.bytes();
        assert_eq!(&b[..4], &0xcafe_2580u32.to_le_bytes());
        assert_eq!(
            u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize,
            b.len() - 48
        );
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), crc32(&b[8..]));
        assert!(p.uri().starts_with("data:audio/vnd.shazam.sig;base64,gCX+y"));
    }

    #[test]
    fn silence_leaves_no_trace() {
        assert_eq!(of(&vec![0.0; 16_000 * 3]).peaks(), 0);
        assert_eq!(of(&[]).peaks(), 0);
    }

    #[test]
    fn lowering_the_rate_keeps_the_music() {
        for rate in [44_100, 48_000, 96_000, 8_000] {
            let x = to_16k(&tone(1000.0, 1.0, rate), rate);
            assert!((x.len() as i32 - 16_000).abs() < 4, "{rate}");
            let mid = &x[4000..12_000];
            let peak = mid.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!((0.38..0.42).contains(&peak), "{rate}: {peak}");
        }
        // duyulmaması gereken tizler katlanıp geri gelmez
        let x = to_16k(&tone(11_000.0, 1.0, 48_000), 48_000);
        assert!(x[4000..12_000].iter().all(|v| v.abs() < 0.01));
    }

    #[test]
    fn same_music_same_print_different_music_different() {
        let noise = |mut seed: u64| -> Vec<f32> {
            let mut hz = 300.0;
            (0..RATE as usize * 6)
                .map(|i| {
                    if i % 3000 == 0 {
                        hz = 260.0 + (next_rand(&mut seed) % 4000) as f32;
                    }
                    let fall = (i % 3000) as f32 / 3000.0;
                    0.3 * (2.0 * PI * hz * i as f32 / RATE as f32).sin() * (1.0 - fall)
                })
                .collect()
        };
        let (a, b) = (of(&noise(1)), of(&noise(2)));
        assert_eq!(a, of(&noise(1)));
        assert!(a.peaks() > 20 && a != b);
        // daha kısık çalınınca tepeler aynı yerde
        let quiet: Vec<f32> = noise(1).iter().map(|v| v * 0.5).collect();
        let q = of(&quiet);
        let spots =
            |p: &Print| -> Vec<(u32, u16)> { p.bands.iter().flatten().map(|p| (p.at, p.bin / 64)).collect() };
        let (sa, sq) = (spots(&a), spots(&q));
        let same = sa.iter().filter(|s| sq.contains(s)).count();
        assert!(same * 10 >= sa.len() * 9, "{same}/{}", sa.len());
    }
}
