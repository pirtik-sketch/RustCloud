//! Rust, eq.rs, 10 bantlı ekolayzer — rodio Source sarmalayıcısı, RBJ peaking biquad, ayarlar anında uygulanır.
//! "Patlamayı önle" açıkken en çok yükseltilen frekans kadar ön kazanç düşürülür. Altında ayrı bir katman olarak
//! seçilen kulaklığın düzeltmesi (headphones.rs) çalışır; kullanıcının ayarı kapalıyken de sürer.

use crate::dsp::soft_limit;
use crate::util::peaking_coeffs;
use rodio::source::SeekError;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const BANDS_HZ: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const BAND_LABELS: [&str; 10] = ["31", "62", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];
const Q: f32 = 1.41;
pub const MAX_DB: f32 = 12.0;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EqConfig {
    pub enabled: bool,
    pub preamp_db: f32,
    pub gains_db: [f32; 10],
    /// yükseltilen bantlar sesi patlatmasın
    pub safe: bool,
}

impl Default for EqConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            gains_db: [0.0; 10],
            safe: false,
        }
    }
}

/// Bant kazançlarının verilen frekanstaki toplam etkisi, dB
pub fn response(gains_db: &[f32; 10], hz: f32) -> f32 {
    const RATE: f32 = 48_000.0;
    let w = std::f32::consts::TAU * hz / RATE;
    let mut db = 0.0;
    for (f, g) in BANDS_HZ.iter().zip(gains_db) {
        if g.abs() < 0.05 {
            continue;
        }
        let c = peaking_coeffs(*f, g.clamp(-MAX_DB, MAX_DB), Q, RATE);
        // |H(e^jw)|²: pay b0..b2, payda 1, a1, a2
        let mag = |a: f32, b: f32, c: f32| {
            let re = a + b * w.cos() + c * (2.0 * w).cos();
            let im = b * w.sin() + c * (2.0 * w).sin();
            re * re + im * im
        };
        db += 10.0 * (mag(c[0], c[1], c[2]) / mag(1.0, c[3], c[4]).max(1e-12)).log10();
    }
    db
}

/// Duyulan aralıkta eğrinin en yüksek noktası, dB (0'dan küçükse 0)
fn peak(curve: impl Fn(f32) -> f32) -> f32 {
    // sivri tepeler iki adımın arasında kalmasın: bant ortalarına da bakılır
    (0..=60)
        .map(|i| 20.0 * 1000f32.powf(i as f32 / 60.0))
        .chain(BANDS_HZ)
        .map(curve)
        .fold(0.0, f32::max)
}

/// Kullanıcının ayarı ve kulaklık düzeltmesi birlikteyken ön kazanç, dB: düzeltmenin tepesi hep geri alınır,
/// "patlamayı önle" açıksa ikisinin toplamının tepesi
fn preamp(cfg: &EqConfig, phones: Option<&[f32; 10]>) -> f32 {
    let own = if cfg.enabled { cfg.effective_preamp() } else { 0.0 };
    let Some(g) = phones else { return own };
    if cfg.enabled && cfg.safe {
        let both = peak(|hz| cfg.response_db(hz) + response(g, hz));
        return cfg.preamp_db.clamp(-MAX_DB, MAX_DB).min(-both);
    }
    own - peak(|hz| response(g, hz))
}

impl EqConfig {
    /// Verilen frekanstaki toplam yükseltme/kısma, dB (ön kazanç hariç)
    pub fn response_db(&self, hz: f32) -> f32 {
        response(&self.gains_db, hz)
    }

    /// Eğrinin en yüksek noktası, dB (0'dan küçükse 0)
    pub fn peak_db(&self) -> f32 {
        peak(|hz| self.response_db(hz))
    }

    /// Ses zincirinde kullanılan ön kazanç, dB
    pub fn effective_preamp(&self) -> f32 {
        let pre = self.preamp_db.clamp(-MAX_DB, MAX_DB);
        if self.safe {
            pre.min(-self.peak_db())
        } else {
            pre
        }
    }
}

/// (Türkçe ad, İngilizce ad, kazançlar)
pub const PRESETS: [(&str, &str, [f32; 10]); 10] = [
    ("Düz", "Flat", [0.0; 10]),
    (
        "Bas güçlendirme",
        "Bass boost",
        [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ),
    (
        "Tiz güçlendirme",
        "Treble boost",
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0],
    ),
    (
        "Vokal",
        "Vocal",
        [-2.0, -2.0, -1.0, 1.0, 3.0, 3.0, 2.0, 1.0, 0.0, -1.0],
    ),
    (
        "Elektronik",
        "Electronic",
        [5.0, 4.0, 1.0, 0.0, -2.0, 1.0, 1.0, 3.0, 4.0, 5.0],
    ),
    (
        "Akustik",
        "Acoustic",
        [4.0, 3.0, 2.0, 1.0, 1.0, 1.0, 2.0, 3.0, 3.0, 2.0],
    ),
    (
        "Gece",
        "Late night",
        [3.0, 2.0, 1.0, 0.0, -1.0, -1.0, 0.0, 1.0, 1.0, 0.0],
    ),
    (
        "Rock",
        "Rock",
        [4.5, 3.5, 2.0, 0.0, -1.0, -0.5, 1.0, 2.5, 3.5, 4.0],
    ),
    (
        "Hip-hop / rap",
        "Hip-hop",
        [6.0, 5.0, 2.0, 1.5, -1.0, -0.5, 1.0, 0.5, 2.0, 3.0],
    ),
    (
        "Küçük hoparlör",
        "Small speakers",
        [-6.0, -3.0, 3.0, 4.0, 2.0, 0.0, 1.0, 2.0, 2.0, 1.0],
    ),
];

/// Arayüz ile ses thread'i arasında paylaşılan ayar
pub struct EqShared {
    cfg: Mutex<EqConfig>,
    common: Arc<Common>,
}

/// Bütün ekolayzerlerin (şarkıya özel olanların da) ortağı
struct Common {
    /// kulaklık düzeltmesi, dB
    phones: Mutex<Option<[f32; 10]>>,
    /// herhangi bir ayar değişince artar
    version: AtomicU64,
}

impl EqShared {
    pub fn new(cfg: EqConfig) -> Arc<Self> {
        Arc::new(Self {
            cfg: Mutex::new(cfg),
            common: Arc::new(Common {
                phones: Mutex::new(None),
                version: AtomicU64::new(1),
            }),
        })
    }

    /// Kulaklık düzeltmesi ortak, bantları ayrı ekolayzer (şarkıya özel ses)
    pub fn sibling(&self, cfg: EqConfig) -> Arc<Self> {
        Arc::new(Self {
            cfg: Mutex::new(cfg),
            common: self.common.clone(),
        })
    }

    pub fn set(&self, cfg: EqConfig) {
        *self.cfg.lock().unwrap() = cfg;
        self.common.version.fetch_add(1, Ordering::Release);
    }

    pub fn set_phones(&self, gains_db: Option<[f32; 10]>) {
        let mut now = self.common.phones.lock().unwrap();
        if *now != gains_db {
            *now = gains_db;
            self.common.version.fetch_add(1, Ordering::Release);
        }
    }

    fn version(&self) -> u64 {
        self.common.version.load(Ordering::Acquire)
    }
}

#[derive(Clone, Copy, Default)]
struct State {
    z1: f32,
    z2: f32,
}

pub struct EqSource<S: Source<Item = f32>> {
    inner: S,
    shared: Arc<EqShared>,
    seen: u64,
    active: bool,
    gain: f32,
    coeffs: Vec<[f32; 5]>,
    states: Vec<Vec<State>>,
    channels: usize,
    rate: u32,
    frame_pos: usize,
    countdown: u32,
}

impl<S: Source<Item = f32>> EqSource<S> {
    pub fn new(inner: S, shared: Arc<EqShared>) -> Self {
        let channels = inner.channels().max(1) as usize;
        let rate = inner.sample_rate();
        let mut s = Self {
            inner,
            shared,
            seen: 0,
            active: false,
            gain: 1.0,
            coeffs: Vec::new(),
            states: vec![Vec::new(); channels],
            channels,
            rate,
            frame_pos: 0,
            countdown: 0,
        };
        s.rebuild();
        s
    }

    fn rebuild(&mut self) {
        self.seen = self.shared.version();
        let cfg = *self.shared.cfg.lock().unwrap();
        let phones = *self.shared.common.phones.lock().unwrap();
        let flat = cfg.gains_db.iter().all(|g| g.abs() < 0.05) && cfg.preamp_db.abs() < 0.05;
        let own = cfg.enabled && !flat;
        self.active = own || phones.is_some();
        self.gain = 10f32.powf(preamp(&cfg, phones.as_ref()) / 20.0);
        let rate = self.rate as f32;
        let layers = [Some(cfg.gains_db).filter(|_| own), phones];
        self.coeffs = layers
            .iter()
            .flatten()
            .flat_map(|gains| BANDS_HZ.iter().zip(gains))
            .filter(|(f, g)| **f < rate * 0.45 && g.abs() >= 0.05)
            .map(|(f, g)| peaking_coeffs(*f, g.clamp(-MAX_DB, MAX_DB), Q, rate))
            .collect();
        let n = self.coeffs.len();
        self.states = vec![vec![State::default(); n]; self.channels];
    }
}

impl<S: Source<Item = f32>> Iterator for EqSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.countdown == 0 {
            self.countdown = 2048;
            if self.shared.version() != self.seen {
                self.rebuild();
            }
        }
        self.countdown -= 1;
        let x = self.inner.next()?;
        if !self.active {
            return Some(x);
        }
        let ch = self.frame_pos % self.channels;
        self.frame_pos = self.frame_pos.wrapping_add(1);
        let mut y = x * self.gain;
        for (c, s) in self.coeffs.iter().zip(self.states[ch].iter_mut()) {
            let out = c[0] * y + s.z1;
            s.z1 = c[1] * y - c[3] * out + s.z2;
            s.z2 = c[2] * y - c[4] * out;
            y = out;
        }
        if !y.is_finite() {
            // sayısal taşma: filtreleri sıfırla, ham örneği ver
            for st in self.states.iter_mut().flatten() {
                *st = State::default();
            }
            return Some(x);
        }
        Some(soft_limit(y))
    }
}

impl<S: Source<Item = f32>> Source for EqSource<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        for st in self.states.iter_mut().flatten() {
            *st = State::default();
        }
        self.frame_pos = 0;
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_follows_the_bands() {
        let mut c = EqConfig::default();
        assert_eq!(c.response_db(1000.0), 0.0);
        c.gains_db[5] = 6.0; // 1 kHz
        assert!(
            (c.response_db(1000.0) - 6.0).abs() < 0.1,
            "{}",
            c.response_db(1000.0)
        );
        assert!(c.response_db(60.0).abs() < 0.3);
        assert!(c.response_db(700.0) < 6.0 && c.response_db(700.0) > 1.0);
    }

    #[test]
    fn safe_mode_never_boosts_past_zero() {
        let mut c = EqConfig {
            enabled: true,
            preamp_db: 3.0,
            safe: true,
            ..EqConfig::default()
        };
        c.gains_db = PRESETS[1].2;
        let pre = c.effective_preamp();
        assert!(pre + c.peak_db() <= 0.01, "{pre} {}", c.peak_db());
        // komşu bantlar üst üste bindiği için tepe, en yüksek banttan büyüktür
        assert!(c.peak_db() > 6.0);
        c.safe = false;
        assert_eq!(c.effective_preamp(), 3.0);
        // yalnızca kısan ayarda ön kazanca dokunulmaz (0'ı aşan hariç)
        let cut = EqConfig {
            gains_db: [-3.0; 10],
            preamp_db: -2.0,
            safe: true,
            ..EqConfig::default()
        };
        assert_eq!(cut.effective_preamp(), -2.0);
    }

    #[test]
    fn headphones_are_a_layer_of_their_own() {
        let mut cfg = EqConfig::default();
        let mut phones = [0.0; 10];
        phones[0] = 6.0;
        phones[5] = -4.0;
        // kullanıcının ekolayzeri kapalı: yalnızca düzeltmenin tepesi geri alınır
        let up = peak(|hz| response(&phones, hz));
        assert!(up > 5.5 && (preamp(&cfg, Some(&phones)) + up).abs() < 1e-4);
        assert_eq!(preamp(&cfg, None), 0.0);
        cfg.enabled = true;
        cfg.gains_db[0] = 6.0;
        cfg.preamp_db = 1.0;
        assert!((preamp(&cfg, Some(&phones)) - (1.0 - up)).abs() < 1e-4);
        // "patlamayı önle": ikisinin toplamı hiçbir yerde 0'ı aşmaz
        cfg.safe = true;
        let pre = preamp(&cfg, Some(&phones));
        assert!(pre < -11.0, "{pre}");
        for hz in [20.0, 31.0, 60.0, 1000.0, 16_000.0] {
            assert!(pre + cfg.response_db(hz) + response(&phones, hz) <= 0.01, "{hz}");
        }
    }

    #[test]
    fn old_settings_without_safe_flag_load() {
        let c: EqConfig = serde_json::from_str(r#"{"enabled":true,"preamp_db":1.0}"#).unwrap();
        assert!(c.enabled && !c.safe && c.gains_db == [0.0; 10]);
    }
}
