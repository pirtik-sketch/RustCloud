//! Rust, beat.rs, vuruş bulma — otomatik DJ için bir kesitin ritim ızgarası (vuruş aralığı, ölçü başı) ve ses düzeyi.
//! Saf hesap: ses cihazı ve ağ gerektirmez, testli.
//!
//! Yol: 22 kHz mono → 6 ms adımlı FFT'ler → yedi bant öbeğinde ani artışlar (vuruş eğrisi) → öz ilinti ile aday
//! tempolar → her aday için ızgarayı (aralık, faz) eğriye oturtma → kesit boyunca tutarlılık denetimi.

use crate::util::fft_magnitudes;

const FFT: usize = 1024;
const HOP: usize = 128;
/// Tempo hep bu sekizli aralıkta verilir (63 → 126, 170 → 85): eşleştirirken katlar aynı sayılır
const SLOW: f64 = 78.0;
const FAST: f64 = 156.0;
/// Bant öbekleri: (alt Hz, üst Hz, kaç alt bant, eğrideki ağırlık)
const GROUPS: [(f64, f64, usize, f32); 7] = [
    (20.0, 75.0, 3, 1.4),
    (75.0, 160.0, 4, 1.0),
    (160.0, 400.0, 4, 0.8),
    (400.0, 1200.0, 4, 0.9),
    (1200.0, 3500.0, 4, 0.9),
    (3500.0, 7000.0, 3, 1.0),
    (7000.0, 10500.0, 3, 1.0),
];

/// Bir kesitin ritmi; zamanlar kesitin başına göre saniye
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// iki vuruş arası
    pub period: f64,
    /// bir ölçünün ilk vuruşu (0 ile 4 × aralık arasında)
    pub first: f64,
    /// 0..1 arası güven; 0,5'in altı "düzenli ritim yok" demek
    pub sure: f32,
}

impl Grid {
    pub fn bpm(&self) -> f64 {
        60.0 / self.period
    }
}

/// Kesitin vuruş eğrileri
pub struct Onsets {
    /// kare/sn
    fps: f64,
    /// ilk karenin ortası (sn)
    start: f64,
    /// bütün bantlar, bas, bas-orta (nota ve akor değişimi), orta-tiz (trampet, el çırpma)
    all: Vec<f32>,
    low: Vec<f32>,
    tone: Vec<f32>,
    high: Vec<f32>,
}

/// Mono örneklerden vuruş eğrisi
pub fn onsets(mono: &[f32], rate: u32) -> Onsets {
    let step = (rate as f64 / 22_050.0).round().max(1.0) as usize;
    let small: Vec<f32> = mono
        .chunks_exact(step)
        .map(|c| c.iter().sum::<f32>() / step as f32)
        .collect();
    let r = rate as f64 / step as f64;
    let fps = r / HOP as f64;
    // alt bantların kova sınırları (logaritmik), öbek numarasıyla
    let mut bands: Vec<(usize, usize, usize)> = Vec::new();
    for (g, (lo, hi, n, _)) in GROUPS.iter().enumerate() {
        for k in 0..*n {
            let hz = |i: usize| lo * (hi / lo).powf(i as f64 / *n as f64);
            let bin = |hz: f64| (hz * FFT as f64 / r).round() as usize;
            let a = bin(hz(k)).max(bands.last().map_or(1, |b| b.1));
            bands.push((a, bin(hz(k + 1)).max(a + 1).min(FFT / 2), g));
        }
    }
    let top = small.iter().fold(1e-4f32, |m, x| m.max(x.abs()));
    let mut before: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
    let mut curves: Vec<Vec<f32>> = vec![Vec::new(); GROUPS.len()];
    let mut i = 0;
    while i + FFT <= small.len() {
        let mags = fft_magnitudes(&small[i..i + FFT]);
        // kulağa yakın: düzeyin logaritması; çok sessiz ayrıntı sayılmaz
        let now: Vec<f32> = bands
            .iter()
            .map(|(a, b, _)| {
                let e: f32 = mags[*a..*b].iter().map(|m| m * m).sum();
                (1.0 + e.sqrt() / top * 2.0).ln()
            })
            .collect();
        let mut rise = [0.0f32; GROUPS.len()];
        if before[0].len() == now.len() {
            for (k, (_, _, g)) in bands.iter().enumerate() {
                rise[*g] += (now[k] - before[0][k]).max(0.0) / GROUPS[*g].2 as f32;
            }
        }
        for (c, x) in curves.iter_mut().zip(rise) {
            c.push(x);
        }
        before = [std::mem::take(&mut before[1]), now];
        i += HOP;
    }
    curves.iter_mut().for_each(|c| level(c, fps));
    let n = curves[0].len();
    let mix = |part: std::ops::Range<usize>| -> Vec<f32> {
        let w: f32 = GROUPS[part.clone()].iter().map(|g| g.3).sum();
        (0..n)
            .map(|i| part.clone().map(|k| curves[k][i] * GROUPS[k].3).sum::<f32>() / w)
            .collect()
    };
    let low = mix(0..2);
    // vuruşun yerini en iyi davul (bas) belli eder: ona ek pay
    let all = mix(0..GROUPS.len())
        .iter()
        .zip(&low)
        .map(|(a, l)| a + 0.4 * l)
        .collect();
    Onsets {
        fps,
        start: FFT as f64 / 2.0 / r,
        all: soften(all),
        low: soften(low),
        tone: soften(mix(1..3)),
        high: soften(mix(3..6)),
    }
}

/// Yavaş değişen düzeyi çıkar, artakalanı aynı ölçeğe getir: sessiz ve gürültülü bantlar eşit söz sahibi olsun
fn level(v: &mut [f32], fps: f64) {
    let w = (fps * 0.8) as usize;
    let n = v.len();
    let mut sum = vec![0.0f64; n + 1];
    for (i, x) in v.iter().enumerate() {
        sum[i + 1] = sum[i] + *x as f64;
    }
    for (i, x) in v.iter_mut().enumerate() {
        let (a, b) = (i.saturating_sub(w), (i + w + 1).min(n));
        *x = (*x - ((sum[b] - sum[a]) / (b - a) as f64) as f32).max(0.0);
    }
    let sd = (v.iter().map(|x| x * x).sum::<f32>() / n.max(1) as f32).sqrt();
    if sd > 1e-6 {
        v.iter_mut().for_each(|x| *x = (*x / sd).min(6.0));
    }
}

/// Birkaç ms'lik oynamalar aynı vuruş sayılsın
fn soften(v: Vec<f32>) -> Vec<f32> {
    let n = v.len();
    (0..n)
        .map(|k| {
            let g = |d: usize| v[k.saturating_sub(d)] + v[(k + d).min(n - 1)];
            0.36 * v[k] + 0.24 * g(1) + 0.08 * g(2)
        })
        .collect()
}

fn at(v: &[f32], x: f64) -> f32 {
    if x < 0.0 {
        return 0.0;
    }
    let i = x as usize;
    match (v.get(i), v.get(i + 1)) {
        (Some(a), Some(b)) => a + (b - a) * (x - i as f64) as f32,
        _ => 0.0,
    }
}

/// `x`ten geçen, `period` aralıklı ızgaranın üstüne düşen değerlerin ortalaması
fn comb(v: &[f32], period: f64, x: f64) -> f32 {
    let (mut s, mut n) = (0.0f32, 0u32);
    let mut x = x.rem_euclid(period);
    while x < v.len() as f64 - 1.0 {
        s += at(v, x);
        n += 1;
        x += period;
    }
    s / n.max(1) as f32
}

/// `x` çevresinde ±`d` kare içindeki en iyi değer
fn comb_near(v: &[f32], period: f64, x: f64, d: i32) -> f32 {
    (-d..=d)
        .map(|k| comb(v, period, x + k as f64))
        .fold(0.0, f32::max)
}

fn best_phase(v: &[f32], period: f64) -> (f64, f32) {
    let mut best = (0.0, f32::MIN);
    let mut p = 0.0;
    while p < period {
        let c = comb(v, period, p);
        if c > best.1 {
            best = (p, c);
        }
        p += 1.0;
    }
    best
}

fn autocorrelation(v: &[f32], lags: usize) -> Vec<f32> {
    let mean = v.iter().sum::<f32>() / v.len().max(1) as f32;
    let c: Vec<f32> = v.iter().map(|x| x - mean).collect();
    let a: Vec<f32> = (0..lags.min(v.len()))
        .map(|lag| {
            let n = c.len() - lag;
            c[..n].iter().zip(&c[lag..]).map(|(x, y)| x * y).sum::<f32>() / n as f32
        })
        .collect();
    let zero = a.first().copied().unwrap_or(1.0).max(1e-9);
    a.into_iter().map(|x| x / zero).collect()
}

impl Onsets {
    /// Kesitin [a, b) saniyeleri arasından ritmi çıkar
    pub fn grid(&self, a: f64, b: f64) -> Option<Grid> {
        let idx = |t: f64| (((t - self.start) * self.fps).max(0.0) as usize).min(self.all.len());
        let (i, j) = (idx(a), idx(b));
        let v = &self.all[i..j];
        if (v.len() as f64) < self.fps * 6.0 {
            return None;
        }
        // 1) aday aralıklar: kaç kare sonra kendine benziyor
        let (short, long) = (self.fps * 60.0 / FAST, self.fps * 60.0 / SLOW);
        let acf = autocorrelation(v, (long * 4.0) as usize + 4);
        let mut cand: Vec<(f64, f32)> = Vec::new();
        let mut t = short;
        while t <= long {
            let s = [1.0, 2.0, 3.0, 4.0].iter().map(|m| at(&acf, t * m)).sum::<f32>() / 4.0;
            cand.push((t, s));
            t += 0.25;
        }
        let n = cand.len();
        let mut peaks: Vec<(f64, f32)> = (0..n)
            .filter(|k| {
                (*k == 0 || cand[*k].1 > cand[k - 1].1) && (*k + 1 == n || cand[*k].1 >= cand[k + 1].1)
            })
            .map(|k| cand[k])
            .collect();
        peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
        peaks.truncate(3);

        // 2) her aday için ince ayar: aralık ve ortadaki vuruşun yeri birlikte
        let mid = v.len() as f64 / 2.0;
        // uçlarda bir kareden az kayacak kadar ince adım
        let fine = 1.0 / mid;
        let mut best: Option<(f64, f64, f32)> = None;
        for (t0, weight) in peaks {
            let mut top = (t0, mid, f32::MIN);
            let k = (0.012 / fine).ceil() as i32;
            for k in -k..=k {
                let t = t0 * (1.0 + k as f64 * fine);
                let mut d = 0.0;
                while d < t {
                    let c = comb(v, t, mid + d);
                    if c > top.2 {
                        top = (t, mid + d, c);
                    }
                    d += 1.0;
                }
            }
            for shrink in [0.25, 0.0625] {
                let (t1, x1, _) = top;
                for k in -4..=4 {
                    let t = t1 * (1.0 + k as f64 * fine * shrink);
                    for d in -4..=4 {
                        let x = x1 + d as f64 * shrink;
                        let c = comb(v, t, x);
                        if c > top.2 {
                            top = (t, x, c);
                        }
                    }
                }
            }
            let score = top.2 * (0.4 + weight.max(0.0));
            if best.map_or(true, |b| score > b.2) {
                best = Some((top.0, top.1, score));
            }
        }
        let (t, x, _) = best?;

        // 3) kesit boyunca tutuyor mu: 8 vuruşluk parçalarda ızgara, o parçanın en iyi yerine yakın mı
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let len = (t * 8.0) as usize;
        let (mut good, mut total) = (0.0f32, 0.0f32);
        let mut s = 0usize;
        while s + len <= v.len() {
            let part = &v[s..s + len];
            let top = best_phase(part, t).1;
            let here = comb_near(part, t, x - s as f64, 2);
            let m = part.iter().sum::<f32>() / len as f32;
            let w = (top - m).max(0.0);
            total += w;
            good += w * (((here - m) / (top - m).max(1e-6) - 0.4) / 0.4).clamp(0.0, 1.0);
            s += len / 2;
        }
        let steady = if total > 0.0 { good / total } else { 0.0 };
        // vuruşlar aradan ne kadar sivriliyor
        let sharp = ((comb(v, t, x) / mean.max(1e-6) - 1.2) / 1.3).clamp(0.0, 1.0);
        let sure = steady * (0.4 + 0.6 * sharp);

        // 4) ölçü başı: dört vuruştan hangisi "bir"
        let four = |v: &[f32]| {
            let v = &v[i..j];
            let mut a = [0.0f32; 4];
            for (k, a) in a.iter_mut().enumerate() {
                *a = comb_near(v, t * 4.0, x + k as f64 * t, 2);
            }
            let mean = a.iter().sum::<f32>() / 4.0;
            a.map(|x| (x - mean) / mean.max(0.05))
        };
        let (low, tone, high) = (four(&self.low), four(&self.tone), four(&self.high));
        let score = |k: usize| {
            let h = |d: usize| high[(k + d) % 4];
            // trampet 2 ve 4'te (ev, pop, rock) ya da yalnızca 3'te (trap ve yarım tempolular)
            let back = (h(1) + h(3) - h(0) - h(2)) / 2.0;
            let half = h(2) - (h(0) + h(1) + h(3)) / 3.0;
            back.max(half) + 0.6 * low[k] + 0.8 * tone[k]
        };
        let bar = (0..4).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(0);
        let period = t / self.fps;
        let first = self.start + (i as f64 + x + bar as f64 * t) / self.fps;
        Some(Grid {
            period,
            first: first.rem_euclid(period * 4.0),
            sure,
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Basit davul: her vuruşta bas, 2 ve 4'te trampet, sekizliklerde zil; ölçü başında ek bas notası
    pub fn drums(bpm: f64, lead: f64, secs: f64, rate: u32) -> Vec<f32> {
        let n = (secs * rate as f64) as usize;
        let mut v = vec![0.0f32; n];
        let mut seed = 9u64;
        let mut hit = |at: f64, len: f64, f: &mut dyn FnMut(f64, f32) -> f32| {
            let s = (at * rate as f64) as usize;
            for i in 0..(len * rate as f64) as usize {
                let noise = (crate::util::next_rand(&mut seed) % 2000) as f32 / 1000.0 - 1.0;
                if let Some(x) = v.get_mut(s + i) {
                    *x += f(i as f64 / rate as f64, noise);
                }
            }
        };
        let beat = 60.0 / bpm;
        let mut k = 0;
        while lead + k as f64 * beat < secs {
            let t = lead + k as f64 * beat;
            let tau = std::f64::consts::TAU;
            hit(t, 0.18, &mut |x, _| {
                ((tau * (48.0 * x + 3.0 * (1.0 - (-x * 40.0).exp()))).sin() * (-x * 18.0).exp()) as f32 * 0.8
            });
            if k % 4 == 0 {
                hit(t, beat * 1.5, &mut |x, _| {
                    ((tau * 98.0 * x).sin() * (-x * 3.0).exp()) as f32 * 0.3
                });
            }
            if k % 2 == 1 {
                hit(t, 0.12, &mut |x, n| n * (-x * 30.0).exp() as f32 * 0.35);
            }
            for half in 0..2 {
                hit(t + half as f64 * beat / 2.0, 0.03, &mut |x, n| {
                    n * (-x * 120.0).exp() as f32 * 0.15
                });
            }
            k += 1;
        }
        v
    }

    fn off(a: f64, b: f64, period: f64) -> f64 {
        let d = (a - b) / period;
        (d - d.round()).abs() * period
    }

    #[test]
    fn finds_tempo_and_downbeat() {
        for (bpm, lead) in [(126.0, 0.353), (98.5, 1.1), (140.0, 0.02), (87.3, 0.6)] {
            for rate in [44_100u32, 48_000] {
                let v = drums(bpm, lead, 30.0, rate);
                let g = onsets(&v, rate).grid(0.0, 30.0).unwrap();
                assert!((g.bpm() - bpm).abs() < 0.05, "{bpm}: {}", g.bpm());
                assert!(g.sure > 0.8, "{bpm}: güven {}", g.sure);
                assert!(
                    off(g.first, lead, g.period) < 0.02,
                    "{bpm}: vuruş {} / {lead}",
                    g.first
                );
                assert!(
                    off(g.first, lead, g.period * 4.0) < 0.02,
                    "{bpm}: ölçü başı {} / {lead}",
                    g.first
                );
            }
        }
    }

    #[test]
    fn half_and_double_time_are_folded() {
        // 170'lik davul 85 sayılır; ikisi de aynı ızgaraya oturur
        let v = drums(170.0, 0.2, 24.0, 44_100);
        let g = onsets(&v, 44_100).grid(0.0, 24.0).unwrap();
        assert!((g.bpm() - 85.0).abs() < 0.05, "{}", g.bpm());
        assert!(off(g.first, 0.2, 60.0 / 170.0) < 0.02);
    }

    #[test]
    fn no_rhythm_no_confidence() {
        // ağır ağır değişen pad ve gürültü
        let mut seed = 5u64;
        let v: Vec<f32> = (0..44_100 * 24)
            .map(|i| {
                let t = i as f32 / 44_100.0;
                let n = (crate::util::next_rand(&mut seed) % 2000) as f32 / 1000.0 - 1.0;
                (t * 220.0 * std::f32::consts::TAU).sin() * (0.3 + 0.2 * (t * 0.7).sin()) + n * 0.02
            })
            .collect();
        let sure = onsets(&v, 44_100).grid(0.0, 24.0).map_or(0.0, |g| g.sure);
        assert!(sure < 0.6, "{sure}");
        // çok kısa kesit
        assert!(onsets(&v[..44_100], 44_100).grid(0.0, 1.0).is_none());
        assert!(onsets(&[], 44_100).grid(0.0, 30.0).is_none());
    }
}
