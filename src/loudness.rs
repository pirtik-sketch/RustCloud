//! Rust, loudness.rs, ses seviyesi eşitleme — ITU-R BS.1770 (K ağırlıklı, iki eşikli) LUFS ölçümü ve parça kazancı.
//! Uzun parçalarda yalnızca aralıklı pencereler ölçülür; sonuç loudness.json'da saklanır.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Mutex;

/// Hedef seviye (LUFS); akış servislerinin çoğuyla aynı
pub const TARGET: f32 = -14.0;
const MAX_BOOST_DB: f32 = 9.0;
const MAX_CUT_DB: f32 = 15.0;

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn tick(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// K ağırlıklama: yüksek raf + yüksek geçiren (katsayılar örnekleme hızına göre türetilir)
fn k_filter(rate: f64) -> [Biquad; 2] {
    let k = (PI * 1_681.974_450_955_533 / rate).tan();
    let q = 0.707_175_236_955_419_6;
    let vh = 10f64.powf(3.999_843_853_973_347 / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        z: [0.0; 2],
    };
    let k = (PI * 38.135_470_876_024_44 / rate).tan();
    let q = 0.500_327_037_323_877_3;
    let a0 = 1.0 + k / q + k * k;
    let high = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        z: [0.0; 2],
    };
    [shelf, high]
}

/// Ses seviyesini 100 ms'lik dilimlerle biriktirir
pub struct Meter {
    ch: usize,
    filters: Vec<[Biquad; 2]>,
    step: usize,
    n: usize,
    sum: f64,
    /// 100 ms'lik enerji ortalamaları; None = pencere arası kopukluk
    parts: Vec<Option<f64>>,
    peak: f32,
}

impl Meter {
    pub fn new(channels: u16, rate: u32) -> Self {
        let ch = channels.max(1) as usize;
        Self {
            ch,
            filters: vec![k_filter(rate.max(8000) as f64); ch],
            step: (rate as usize / 10).max(1),
            n: 0,
            sum: 0.0,
            parts: Vec::new(),
            peak: 0.0,
        }
    }

    pub fn push(&mut self, interleaved: &[f32]) {
        for frame in interleaved.chunks_exact(self.ch) {
            for (c, x) in frame.iter().enumerate() {
                let x = if x.is_finite() { *x } else { 0.0 };
                self.peak = self.peak.max(x.abs());
                let f = &mut self.filters[c];
                let y = f[0].tick(x as f64);
                let y = f[1].tick(y);
                self.sum += y * y;
            }
            self.n += 1;
            if self.n == self.step {
                self.parts.push(Some(self.sum / self.step as f64));
                self.sum = 0.0;
                self.n = 0;
            }
        }
    }

    /// Ölçülmeyen bir bölüm atlandı: dilimler birbirine bağlanmasın
    pub fn gap(&mut self) {
        self.sum = 0.0;
        self.n = 0;
        self.parts.push(None);
        for f in &mut self.filters {
            for b in f {
                b.z = [0.0; 2];
            }
        }
    }

    /// (LUFS, örnek tepe değeri); sessiz ya da çok kısa kayıtta None
    pub fn finish(&self) -> Option<(f32, f32)> {
        // 400 ms'lik, %75 örtüşen bloklar
        let blocks: Vec<f64> = self
            .parts
            .windows(4)
            .filter_map(|w| {
                let mut s = 0.0;
                for p in w {
                    s += (*p)?;
                }
                Some(s / 4.0)
            })
            .collect();
        let lufs = |e: f64| -0.691 + 10.0 * e.max(1e-12).log10();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
        let loud: Vec<f64> = blocks.into_iter().filter(|e| lufs(*e) > -70.0).collect();
        if loud.is_empty() {
            return None;
        }
        let gate = lufs(mean(&loud)) - 10.0;
        let kept: Vec<f64> = loud.into_iter().filter(|e| lufs(*e) > gate).collect();
        Some((lufs(mean(&kept)) as f32, self.peak))
    }
}

/// Parçayı hedefe taşıyan kazanç (çarpan). Tepe değeri 1'i en fazla 2 dB aşacak kadar yükseltilir;
/// aşan kısmı yumuşak sınırlayıcı alır.
pub fn gain_for(lufs: f32, peak: f32) -> f32 {
    if !lufs.is_finite() {
        return 1.0;
    }
    let head = if peak > 1e-4 {
        -20.0 * peak.log10() + 2.0
    } else {
        MAX_BOOST_DB
    };
    let db = (TARGET - lufs)
        .min(head.max(0.0))
        .clamp(-MAX_CUT_DB, MAX_BOOST_DB);
    10f32.powf(db / 20.0)
}

// ---------------------------------------------------------------- önbellek

type Cache = HashMap<u64, (f32, f32)>;
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn path() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("loudness.json"))
}

pub fn cached(id: u64) -> Option<(f32, f32)> {
    let mut c = CACHE.lock().unwrap();
    c.get_or_insert_with(|| {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    })
    .get(&id)
    .copied()
}

pub fn remember(id: u64, lufs: f32, peak: f32) {
    let _ = cached(id); // dosya okunmuş olsun
    let body = {
        let mut c = CACHE.lock().unwrap();
        let map = c.get_or_insert_with(HashMap::new);
        if map.len() > 5000 {
            map.clear();
        }
        map.insert(id, (lufs, peak));
        serde_json::to_string(&*map).ok()
    };
    if let (Some(p), Some(body)) = (path(), body) {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, secs: f32, hz: f32, amp: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize)
            .flat_map(|i| {
                let s = (2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin() * amp;
                [s, s]
            })
            .collect()
    }

    fn measure(rate: u32, v: &[f32]) -> f32 {
        let mut m = Meter::new(2, rate);
        for c in v.chunks(4096) {
            m.push(c);
        }
        m.finish().unwrap().0
    }

    #[test]
    fn reference_tone_reads_like_the_standard() {
        // EBU Tech 3341: 1 kHz stereo sinüs, tepe -23 dBFS → -23 LUFS (±0,1)
        for rate in [44_100, 48_000] {
            let v = measure(rate, &tone(rate, 10.0, 1000.0, 10f32.powf(-23.0 / 20.0)));
            assert!((v + 23.0).abs() < 0.1, "{rate} Hz: {v}");
        }
    }

    #[test]
    fn quiet_parts_are_gated() {
        // -20 LUFS'luk bölümün yanında uzun sessizlik ortalamayı düşürmemeli
        let amp = 10f32.powf(-20.0 / 20.0);
        let mut v = tone(44_100, 6.0, 1000.0, amp);
        v.extend(tone(44_100, 12.0, 1000.0, amp * 0.001));
        let l = measure(44_100, &v);
        assert!((l + 20.0).abs() < 0.4, "{l}");
    }

    #[test]
    fn silence_has_no_level_and_gap_splits() {
        let mut m = Meter::new(2, 44_100);
        m.push(&vec![0.0; 44_100 * 4]);
        assert!(m.finish().is_none());
        let mut m = Meter::new(2, 44_100);
        for _ in 0..4 {
            m.push(&tone(44_100, 0.3, 1000.0, 0.1)); // tek başına 400 ms'ye yetmez
            m.gap();
        }
        assert!(m.finish().is_none());
    }

    #[test]
    fn gain_is_bounded() {
        assert!((gain_for(-14.0, 0.9) - 1.0).abs() < 1e-3);
        assert!(gain_for(-8.0, 1.0) < 0.52); // -6 dB
                                             // sessiz ama tepesi yüksek kayıt fazla açılmaz
        assert!(gain_for(-24.0, 0.9) < 1.45);
        assert!(gain_for(-40.0, 0.01) <= 10f32.powf(9.0 / 20.0) + 1e-3);
        assert_eq!(gain_for(f32::NAN, 1.0), 1.0);
    }
}
