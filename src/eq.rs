//! Rust, eq.rs, 10 bantlı ekolayzer — rodio Source sarmalayıcısı, RBJ peaking biquad, ayarlar anında uygulanır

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
}

impl Default for EqConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            gains_db: [0.0; 10],
        }
    }
}

/// (Türkçe ad, İngilizce ad, kazançlar)
pub const PRESETS: [(&str, &str, [f32; 10]); 7] = [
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
];

/// Arayüz ile ses thread'i arasında paylaşılan ayar
pub struct EqShared {
    cfg: Mutex<EqConfig>,
    version: AtomicU64,
}

impl EqShared {
    pub fn new(cfg: EqConfig) -> Arc<Self> {
        Arc::new(Self {
            cfg: Mutex::new(cfg),
            version: AtomicU64::new(1),
        })
    }

    pub fn set(&self, cfg: EqConfig) {
        *self.cfg.lock().unwrap() = cfg;
        self.version.fetch_add(1, Ordering::Release);
    }

    fn snapshot(&self) -> (u64, EqConfig) {
        (self.version.load(Ordering::Acquire), *self.cfg.lock().unwrap())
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
        let (version, cfg) = self.shared.snapshot();
        self.seen = version;
        let flat = cfg.gains_db.iter().all(|g| g.abs() < 0.05) && cfg.preamp_db.abs() < 0.05;
        self.active = cfg.enabled && !flat;
        self.gain = 10f32.powf(cfg.preamp_db.clamp(-MAX_DB, MAX_DB) / 20.0);
        let nyquist_guard = self.rate as f32 * 0.45;
        self.coeffs = BANDS_HZ
            .iter()
            .zip(cfg.gains_db.iter())
            .filter(|(f, g)| **f < nyquist_guard && g.abs() >= 0.05)
            .map(|(f, g)| peaking_coeffs(*f, g.clamp(-MAX_DB, MAX_DB), Q, self.rate as f32))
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
            if self.shared.version.load(Ordering::Acquire) != self.seen {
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
        Some(y.clamp(-1.0, 1.0))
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
