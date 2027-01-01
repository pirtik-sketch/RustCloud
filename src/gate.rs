//! Rust, gate.rs, sesi yumuşakça kapatıp açan kapı — duraklatınca, sürdürünce ve parça atlayınca ses "çat" diye kesilmez.
//! Kapı tam kapanınca kaynaktan örnek çekilmez: müzik kaldığı örnekten sürer. Biri konuşunca (`duck`, bkz. duck.rs) ve
//! uyku zamanlayıcısının son dakikalarında (`dim`, bkz. continuer.rs) müziğin kısılması da buradan geçer.

use rodio::source::SeekError;
use rodio::Source;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

/// Tam açıktan tam kapalıya
pub const CLOSE: Duration = Duration::from_millis(180);
const OPEN: Duration = Duration::from_millis(120);

/// Kısılma ve geri açılma hızı (hedefe yaklaşma süresi)
const DUCK_DOWN: f32 = 0.09;
const DUCK_UP: f32 = 0.45;
/// Çalan her şeyin çarpıldığı düzeyler (f32 bitleri); 1 = kısılmıyor
static DUCK: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());
static DIM: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());
/// Sol/sağ dengesi, -1..1
static BALANCE: AtomicU32 = AtomicU32::new(0);
/// Dengenin yerine oturma süresi: sürgü çekilirken hışırtı olmasın
const LEAN: f32 = 0.03;

/// Müziği `to` düzeyine (0..1) yumuşakça indir ya da çıkar
pub fn duck(to: f32) {
    DUCK.store(to.clamp(0.0, 1.0).to_bits(), Relaxed);
}

pub fn ducked() -> f32 {
    f32::from_bits(DUCK.load(Relaxed))
}

/// Uykuya dalarken: müzik yavaş yavaş bu düzeye iner
pub fn dim(to: f32) {
    DIM.store(to.clamp(0.0, 1.0).to_bits(), Relaxed);
}

pub fn dimmed() -> f32 {
    f32::from_bits(DIM.load(Relaxed))
}

/// Sol/sağ dengesi: -1 yalnız sol, 0 ortada, 1 yalnız sağ
pub fn balance(to: f32) {
    BALANCE.store(to.clamp(-1.0, 1.0).to_bits(), Relaxed);
}

/// Bir sink'teki kaynakların ortak kapısı
pub struct Gate {
    open: AtomicBool,
    /// ses tamamen kısıldı
    shut: AtomicBool,
}

impl Gate {
    pub fn new(open: bool) -> Arc<Self> {
        Arc::new(Self {
            open: AtomicBool::new(open),
            shut: AtomicBool::new(!open),
        })
    }
    pub fn open(&self) {
        self.shut.store(false, Relaxed);
        self.open.store(true, Relaxed);
    }
    pub fn close(&self) {
        self.shut.store(false, Relaxed);
        self.open.store(false, Relaxed);
    }
    pub fn is_shut(&self) -> bool {
        self.shut.load(Relaxed)
    }
}

pub struct GateSource<S: Source<Item = f32>> {
    inner: S,
    gate: Arc<Gate>,
    /// 0 kapalı, 1 açık
    level: f32,
    gain: f32,
    up: f32,
    down: f32,
    /// kısılma: şu anki düzey ve kare başına yaklaşma oranları
    duck: f32,
    duck_step: [f32; 2],
    lean: f32,
    lean_step: f32,
    channels: u16,
    at: u16,
}

impl<S: Source<Item = f32>> GateSource<S> {
    pub fn new(inner: S, gate: Arc<Gate>) -> Self {
        let step = |d: Duration| 1.0 / (d.as_secs_f32() * inner.sample_rate().max(1) as f32);
        let level = if gate.open.load(Relaxed) { 1.0 } else { 0.0 };
        let near = |secs: f32| 1.0 - (-1.0 / (secs * inner.sample_rate().max(1) as f32)).exp();
        Self {
            duck: ducked() * dimmed(),
            duck_step: [near(DUCK_DOWN), near(DUCK_UP)],
            lean: f32::from_bits(BALANCE.load(Relaxed)),
            lean_step: near(LEAN),
            up: step(OPEN),
            down: step(CLOSE),
            channels: inner.channels().max(1),
            inner,
            gate,
            level,
            gain: level,
            at: 0,
        }
    }

    /// Kare başına bir kez: düzeyi hedefe doğru ilerlet
    fn step(&mut self) {
        let to = ducked() * dimmed();
        if self.duck != to {
            self.duck += (to - self.duck) * self.duck_step[usize::from(to > self.duck)];
            if (self.duck - to).abs() < 1e-3 {
                self.duck = to;
            }
        }
        let to = f32::from_bits(BALANCE.load(Relaxed));
        if self.lean != to {
            self.lean += (to - self.lean) * self.lean_step;
            if (self.lean - to).abs() < 1e-3 {
                self.lean = to;
            }
        }
        let open = self.gate.open.load(Relaxed);
        if open && self.level >= 1.0 {
            return;
        }
        self.level = if open {
            (self.level + self.up).min(1.0)
        } else {
            (self.level - self.down).max(0.0)
        };
        if !open && self.level == 0.0 {
            self.gate.shut.store(true, Relaxed);
        }
        // iki ucu da yumuşak eğri
        self.gain = self.level * self.level * (3.0 - 2.0 * self.level);
    }
}

impl<S: Source<Item = f32>> Iterator for GateSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at == 0 {
            self.step();
        }
        let side = self.at;
        self.at = (self.at + 1) % self.channels;
        if self.level == 0.0 && !self.gate.open.load(Relaxed) {
            return Some(0.0);
        }
        let mut gain = self.gain * self.duck;
        if self.lean != 0.0 && self.channels > 1 {
            // öteki yan kısılır, yaslanılan yan olduğu gibi kalır
            gain *= match side {
                0 => 1.0 - self.lean.max(0.0),
                1 => 1.0 + self.lean.min(0.0),
                _ => 1.0,
            };
        }
        self.inner.next().map(|x| x * gain)
    }
}

impl<S: Source<Item = f32>> Source for GateSource<S> {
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
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 kHz'lik stereo sayaç: çekilen kareler sayılabilsin
    struct Ones(u32);
    impl Iterator for Ones {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            self.0 += 1;
            Some(1.0)
        }
    }
    impl Source for Ones {
        fn current_frame_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> u16 {
            2
        }
        fn sample_rate(&self) -> u32 {
            1000
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }

    #[test]
    fn leaning_to_one_side_quiets_the_other() {
        let gate = Gate::new(true);
        let mut s = GateSource::new(Ones(0), gate);
        s.lean = 0.4; // ortak ayara dokunmadan: öteki denemeler etkilenmesin
        let (l, r) = (s.next().unwrap(), s.next().unwrap());
        assert!((0.58..0.66).contains(&l) && r == 1.0, "{l} {r}");
        // yerine yumuşakça oturur
        let out: Vec<f32> = (0..400).map(|_| s.next().unwrap()).collect();
        assert!(out
            .chunks(2)
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .all(|w| w[1] >= w[0]));
        assert_eq!(out[398], 1.0);
    }

    #[test]
    fn closes_smoothly_and_keeps_its_place() {
        let gate = Gate::new(true);
        let mut s = GateSource::new(Ones(0), gate.clone());
        assert!((0..20).all(|_| s.next() == Some(1.0)));
        gate.close();
        let out: Vec<f32> = (0..400).map(|_| s.next().unwrap()).collect();
        // iki kanal birlikte, adım adım, sıçramadan 0'a
        assert!(out.chunks(2).all(|f| f[0] == f[1]));
        assert!(out.windows(3).all(|w| w[0] >= w[2] && w[0] - w[2] < 0.02));
        assert_eq!(out[380], 0.0);
        assert!(gate.is_shut());
        let taken = s.inner.0;
        assert!((0..100).all(|_| s.next() == Some(0.0)));
        assert_eq!(s.inner.0, taken); // kapalıyken müzik ilerlemez
        gate.open();
        assert!(!gate.is_shut());
        let out: Vec<f32> = (0..260).map(|_| s.next().unwrap()).collect();
        assert!(out[0] < 0.01 && out.windows(3).all(|w| w[2] >= w[0]));
        assert_eq!(out[258], 1.0);
        // kapalı kapıyla kurulan kaynak sessiz bekler
        let shut = Gate::new(false);
        assert!(shut.is_shut());
        assert_eq!(GateSource::new(Ones(0), shut).next(), Some(0.0));
    }
}
