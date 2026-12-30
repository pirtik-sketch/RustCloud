//! Rust, ambience.rs, müziğin altında ortam sesleri — yağmur, şömine, rüzgâr, deniz, yaz gecesi, plak cızırtısı.
//! Ses dosyası yok: hepsi süzülmüş gürültü ve küçük olaylardan o an hesaplanır, hiç başa sarmaz.

use rodio::Source;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Air {
    Rain,
    Fire,
    Wind,
    Sea,
    Night,
    Vinyl,
}

pub const COUNT: usize = 6;

impl Air {
    pub const ALL: [Air; COUNT] = [Air::Rain, Air::Fire, Air::Wind, Air::Sea, Air::Night, Air::Vinyl];

    pub fn name(self) -> &'static str {
        match self {
            Air::Rain => t!("Yağmur", "Rain"),
            Air::Fire => t!("Şömine", "Fireplace"),
            Air::Wind => t!("Kar rüzgârı", "Snow wind"),
            Air::Sea => t!("Deniz", "Sea"),
            Air::Night => t!("Yaz gecesi", "Summer night"),
            Air::Vinyl => t!("Plak cızırtısı", "Vinyl crackle"),
        }
    }
}

/// Arayüz yazar, ses thread'i okur (kilitsiz)
#[derive(Default)]
pub struct Levels {
    /// istenen düzeyler, 0..1
    want: [AtomicU32; COUNT],
    /// kullanıcı açık tutuyor
    on: AtomicBool,
    /// müzik çalmasa da duyulsun
    alone: AtomicBool,
    /// şu an duyulsun mu; kapanınca yumuşakça susar
    open: AtomicBool,
    /// şu an gerçekten ses çıkıyor
    alive: AtomicBool,
}

impl Levels {
    pub fn set(&self, a: Air, v: f32) {
        self.want[a as usize].store(v.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    pub fn set_mode(&self, on: bool, alone: bool) {
        self.on.store(on, Relaxed);
        self.alone.store(alone, Relaxed);
    }

    /// Ses thread'i her turda bildirir: müzik çalıyor mu
    pub fn follow(&self, music: bool) {
        let open = self.on.load(Relaxed) && (music || self.alone.load(Relaxed));
        self.open.store(open, Relaxed);
    }

    /// Çalınacak bir şey var mı
    pub fn wanted(&self) -> bool {
        self.open.load(Relaxed) && (0..COUNT).any(|i| self.level(i) > 0.0)
    }

    /// Son ses de sönmüş mü
    pub fn silent(&self) -> bool {
        !self.alive.load(Relaxed)
    }

    fn level(&self, i: usize) -> f32 {
        f32::from_bits(self.want[i].load(Relaxed))
    }
}

pub const RATE: u32 = 44_100;
const SR: f32 = RATE as f32;
/// Düzeyler bu kadar örnekte bir okunur
const BLOCK: u32 = 64;

// ---------------------------------------------------------------- yapı taşları

/// Hızlı rastgele sayı
struct Dice(u32);

impl Dice {
    /// 0..1
    fn unit(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// -1..1 beyaz gürültü
    fn noise(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }

    /// Saniyede ortalama `rate` kez olan bir olay bu örnekte oldu mu
    fn happens(&mut self, rate: f32) -> bool {
        self.unit() < rate / SR
    }
}

/// Tek kutuplu alçak geçiren
#[derive(Default, Clone, Copy)]
struct Low(f32);

impl Low {
    fn run(&mut self, x: f32, hz: f32) -> f32 {
        // hz ≪ örnekleme hızı için yeterince doğru, ucuz katsayı
        let k = (TAU * hz / SR).min(1.0);
        self.0 += (x - self.0) * k;
        self.0
    }

    fn high(&mut self, x: f32, hz: f32) -> f32 {
        x - self.run(x, hz)
    }
}

/// İki kutuplu bant geçiren (TPT durum değişkenli süzgeç)
#[derive(Default, Clone, Copy)]
struct Band {
    a: f32,
    b: f32,
}

impl Band {
    fn run(&mut self, x: f32, hz: f32, q: f32) -> f32 {
        let g = (PI * (hz / SR).min(0.45)).tan();
        let k = 1.0 / q;
        let v1 = (self.a + g * (x - self.b)) / (1.0 + g * (g + k));
        let v2 = self.b + g * v1;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        v1 * k
    }
}

/// Beyaz gürültüden pembe gürültü (Paul Kellet'in süzgeci): her oktavda eşit güç, doğadaki sesler gibi
#[derive(Default, Clone, Copy)]
struct Pink([f32; 3]);

impl Pink {
    fn run(&mut self, x: f32) -> f32 {
        let b = &mut self.0;
        b[0] = 0.99765 * b[0] + x * 0.099_046;
        b[1] = 0.963 * b[1] + x * 0.296_516;
        b[2] = 0.57 * b[2] + x * 1.052_691;
        (b[0] + b[1] + b[2] + x * 0.1848) * 0.32
    }
}

/// Yavaşça gezinen değer, 0..1: rastgele hedefler arasında yumuşak geçiş
struct Drift {
    from: f32,
    to: f32,
    at: f32,
    len: f32,
    span: (f32, f32),
}

impl Drift {
    /// `span`: iki hedef arası, sn
    fn new(a: f32, b: f32) -> Self {
        Self {
            from: 0.5,
            to: 0.5,
            at: 0.0,
            len: 0.01,
            span: (a, b),
        }
    }

    fn run(&mut self, d: &mut Dice) -> f32 {
        self.at += 1.0 / SR;
        if self.at >= self.len {
            self.at = 0.0;
            self.from = self.to;
            self.to = d.unit();
            self.len = d.range(self.span.0, self.span.1);
        }
        let t = self.at / self.len;
        self.from + (self.to - self.from) * t * t * (3.0 - 2.0 * t)
    }
}

/// Kısa, sönen bir ses: damla, çıtırtı
#[derive(Clone, Copy, Default)]
struct Ping {
    phase: f32,
    step: f32,
    /// her örnekte frekansın katsayısı (damlada yukarı kayar)
    bend: f32,
    level: f32,
    fall: f32,
    /// 0 saf ton, 1 saf gürültü
    rough: f32,
    left: f32,
    right: f32,
}

impl Ping {
    fn new(hz: f32, bend: f32, ms: f32, level: f32, rough: f32, pan: f32) -> Self {
        Self {
            phase: 0.0,
            step: TAU * hz / SR,
            bend: 1.0 + bend / SR,
            level,
            fall: (-1.0 / (ms * 0.001 * SR)).exp(),
            rough,
            left: (1.0 - pan).min(1.0),
            right: (1.0 + pan).min(1.0),
        }
    }
}

/// Aynı anda çınlayan kısa sesler; yer kalmadıysa en eskinin yerine
struct Pings<const N: usize> {
    all: [Ping; N],
    next: usize,
}

impl<const N: usize> Pings<N> {
    fn new() -> Self {
        Self {
            all: [Ping::default(); N],
            next: 0,
        }
    }

    fn add(&mut self, p: Ping) {
        self.all[self.next] = p;
        self.next = (self.next + 1) % N;
    }

    fn run(&mut self, d: &mut Dice) -> [f32; 2] {
        let mut out = [0.0; 2];
        for p in self.all.iter_mut().filter(|p| p.level > 1e-5) {
            p.phase = (p.phase + p.step) % TAU;
            p.step = (p.step * p.bend).min(2.6);
            let tone = p.phase.sin();
            let v = p.level * (tone + (d.noise() - tone) * p.rough);
            p.level *= p.fall;
            out[0] += v * p.left;
            out[1] += v * p.right;
        }
        out
    }
}

// ---------------------------------------------------------------- sesler

/// Sağ ve sol birbirinden bağımsız ama ortak bir çekirdekle: geniş, ortası boş olmayan gürültü
fn wide(d: &mut Dice) -> [f32; 2] {
    let mid = d.noise() * 0.5;
    [mid + d.noise() * 0.8, mid + d.noise() * 0.8]
}

struct Rain {
    hiss: [(Pink, Low, Low, Low); 2],
    body: [(Low, Low); 2],
    sway: Drift,
    drops: Pings<36>,
}

impl Rain {
    fn new() -> Self {
        Self {
            hiss: Default::default(),
            body: Default::default(),
            sway: Drift::new(2.5, 7.0),
            drops: Pings::new(),
        }
    }

    fn run(&mut self, d: &mut Dice) -> [f32; 2] {
        let sway = 0.78 + 0.44 * self.sway.run(d);
        if d.happens(70.0 * sway) {
            // uzak damlalar çok ve kısık, yakındakiler seyrek ve tok
            let near = d.unit().powi(6);
            let hz = d.range(1300.0, 4400.0) * (1.0 - 0.55 * near);
            let level = 0.012 + 0.110 * near + 0.030 * d.unit().powi(2);
            let pan = d.noise() * 0.85;
            self.drops.add(Ping::new(
                hz,
                26.0 + 40.0 * near,
                2.5 + 9.0 * near,
                level,
                0.25,
                pan,
            ));
        }
        let mut out = self.drops.run(d);
        let (n, q) = (wide(d), wide(d));
        for c in 0..2 {
            let (pink, h, l1, l2) = &mut self.hiss[c];
            // geniş, yumuşak hışırtı: tizleri havada erimiş
            let x = h.high(pink.run(n[c]), 420.0);
            let x = l2.run(l1.run(x, 5200.0), 8200.0);
            let (b1, b2) = &mut self.body[c];
            let low = b2.run(b1.run(q[c], 170.0), 240.0);
            out[c] += (x * 0.27 + low * 0.42) * sway;
        }
        out
    }
}

struct Fire {
    roar: [(Low, Low); 2],
    hiss: [Band; 2],
    flutter: Drift,
    /// çıtırtılar öbek öbek gelir
    mood: Drift,
    snaps: Pings<20>,
}

impl Fire {
    fn new() -> Self {
        Self {
            roar: Default::default(),
            hiss: Default::default(),
            flutter: Drift::new(0.08, 0.35),
            mood: Drift::new(0.5, 3.2),
            snaps: Pings::new(),
        }
    }

    fn run(&mut self, d: &mut Dice) -> [f32; 2] {
        let mood = self.mood.run(d);
        let flutter = 0.55 + 0.9 * self.flutter.run(d);
        if d.happens(1.5 + 26.0 * mood * mood * mood) {
            let big = d.unit().powi(5);
            let hz = d.range(1100.0, 5200.0) * (1.0 - 0.72 * big);
            let ms = d.range(0.5, 2.4) + 9.0 * big;
            let level = 0.03 + 0.10 * d.unit().powi(2) + 0.26 * big;
            let pan = d.noise() * 0.5;
            self.snaps.add(Ping::new(hz, -18.0, ms, level, 0.72, pan));
        }
        let mut out = self.snaps.run(d);
        let (n, q) = (wide(d), wide(d));
        for c in 0..2 {
            let (a, b) = &mut self.roar[c];
            let low = b.run(a.run(n[c], 150.0), 210.0);
            let air = self.hiss[c].run(q[c], 2300.0, 0.7);
            out[c] += low * 1.35 * flutter + air * 0.020 * (0.5 + mood);
        }
        out
    }
}

struct Wind {
    noise: [(Pink, Low); 2],
    bands: [(Band, Band, Low, Low); 2],
    gust: Drift,
    /// ıslığın perdesi her kulakta ayrı gezinir
    tune: [Drift; 2],
}

impl Wind {
    fn new() -> Self {
        Self {
            noise: Default::default(),
            bands: Default::default(),
            gust: Drift::new(2.4, 7.5),
            tune: [Drift::new(1.6, 5.0), Drift::new(1.9, 5.6)],
        }
    }

    fn run(&mut self, d: &mut Dice) -> [f32; 2] {
        let gust = self.gust.run(d);
        let force = 0.22 + 0.95 * gust * gust;
        let n = wide(d);
        let mut out = [0.0; 2];
        for c in 0..2 {
            let t = self.tune[c].run(d);
            let (pink, top) = &mut self.noise[c];
            let x = top.run(pink.run(n[c]), 1500.0);
            let (moan, whistle, l1, l2) = &mut self.bands[c];
            let hz = 190.0 + 260.0 * gust + 130.0 * t;
            let a = moan.run(x, hz, 1.8);
            // sertleşince ince bir ıslık belirir
            let b = whistle.run(x, hz * 2.6 + 240.0 * t, 8.0);
            let deep = l2.run(l1.run(x, 150.0), 240.0);
            out[c] = (a * 0.36 + b * 0.62 * gust * gust + deep * 0.10) * force;
        }
        out
    }
}

/// Bir dalga: kabarır, kırılır, köpürerek çekilir
struct Wave {
    at: f32,
    len: f32,
    size: f32,
    pan: f32,
    foam: [(Pink, Low, Low); 2],
}

impl Wave {
    fn new(at: f32) -> Self {
        Self {
            at,
            len: 11.0,
            size: 0.8,
            pan: 0.0,
            foam: Default::default(),
        }
    }

    fn run(&mut self, d: &mut Dice, n: [f32; 2]) -> [f32; 2] {
        self.at += 1.0 / (self.len * SR);
        if self.at >= 1.0 {
            self.at = 0.0;
            self.len = d.range(8.5, 14.0);
            self.size = d.range(0.55, 1.0);
            self.pan = d.noise() * 0.5;
        }
        const CREST: f32 = 0.34;
        let (body, bright) = if self.at < CREST {
            let t = self.at / CREST;
            (t * t * t, t * t)
        } else {
            let t = (self.at - CREST) / (1.0 - CREST);
            ((1.0 - t).powi(3), (1.0 - t).powi(2))
        };
        let cut = 240.0 + 3600.0 * bright * self.size;
        let mut out = [0.0; 2];
        for c in 0..2 {
            let (pink, l, h) = &mut self.foam[c];
            let side = if c == 0 { 1.0 - self.pan } else { 1.0 + self.pan };
            let x = h.high(pink.run(n[c]), 90.0);
            out[c] = l.run(x, cut) * body * self.size * side * 0.52;
        }
        out
    }
}

struct Sea {
    waves: [Wave; 3],
    deep: [(Low, Low); 2],
}

impl Sea {
    fn new() -> Self {
        Self {
            waves: [Wave::new(0.28), Wave::new(0.61), Wave::new(0.93)],
            deep: Default::default(),
        }
    }

    fn run(&mut self, d: &mut Dice) -> [f32; 2] {
        let mut out = [0.0; 2];
        for w in &mut self.waves {
            let n = wide(d);
            let v = w.run(d, n);
            out[0] += v[0];
            out[1] += v[1];
        }
        let n = wide(d);
        for c in 0..2 {
            let (a, b) = &mut self.deep[c];
            out[c] += b.run(a.run(n[c], 90.0), 140.0) * 0.8;
        }
        out
    }
}

/// Bir cırcır böceği: kısa titreşimlerden oluşan cırıltılar, arada dinlenir
struct Cricket {
    hz: f32,
    phase: f32,
    /// cırıltının içindeki yer, sn
    at: f32,
    pulses: u32,
    rest: f32,
    level: f32,
    pan: f32,
}

impl Cricket {
    fn new(hz: f32, level: f32, pan: f32) -> Self {
        Self {
            hz,
            phase: 0.0,
            at: 0.0,
            pulses: 3,
            rest: 0.3,
            level,
            pan,
        }
    }

    fn run(&mut self, d: &mut Dice) -> [f32; 2] {
        const PULSE: f32 = 0.030;
        self.at += 1.0 / SR;
        let song = self.pulses as f32 * PULSE;
        if self.at >= song + self.rest {
            self.at = 0.0;
            self.pulses = 3 + (d.unit() * 2.0) as u32;
            // arada bir uzunca susar
            self.rest = if d.unit() < 0.06 {
                d.range(1.5, 5.0)
            } else {
                d.range(0.28, 0.46)
            };
        }
        if self.at >= song {
            return [0.0; 2];
        }
        let t = (self.at % PULSE) / PULSE;
        let shape = if t < 0.62 {
            (PI * t / 0.62).sin().powi(2)
        } else {
            0.0
        };
        self.phase = (self.phase + TAU * self.hz * (1.0 - 0.025 * t) / SR) % TAU;
        let v = (self.phase.sin() + 0.16 * (2.0 * self.phase).sin()) * shape * self.level;
        [v * (1.0 - self.pan).min(1.0), v * (1.0 + self.pan).min(1.0)]
    }
}

struct Night {
    crickets: [Cricket; 4],
    air: [(Low, Low); 2],
    breeze: Drift,
}

impl Night {
    fn new() -> Self {
        Self {
            crickets: [
                Cricket::new(4150.0, 0.030, -0.55),
                Cricket::new(4420.0, 0.019, 0.65),
                Cricket::new(3890.0, 0.012, 0.15),
                Cricket::new(4710.0, 0.009, -0.9),
            ],
            air: Default::default(),
            breeze: Drift::new(3.0, 8.0),
        }
    }

    fn run(&mut self, d: &mut Dice) -> [f32; 2] {
        let mut out = [0.0; 2];
        for c in &mut self.crickets {
            let v = c.run(d);
            out[0] += v[0];
            out[1] += v[1];
        }
        let breeze = 0.5 + 0.8 * self.breeze.run(d);
        let n = wide(d);
        for c in 0..2 {
            let (a, b) = &mut self.air[c];
            out[c] += b.run(a.run(n[c], 340.0), 520.0) * 0.20 * breeze;
        }
        out
    }
}

struct Vinyl {
    ticks: Pings<14>,
    dust: [Band; 2],
    rumble: (Low, Low),
    /// plağın dönüşü, 0..1 (33⅓ devir)
    turn: f32,
}

impl Vinyl {
    fn new() -> Self {
        Self {
            ticks: Pings::new(),
            dust: Default::default(),
            rumble: Default::default(),
            turn: 0.0,
        }
    }

    fn run(&mut self, d: &mut Dice) -> [f32; 2] {
        self.turn += (100.0 / 3.0 / 60.0) / SR;
        let scratch = self.turn >= 1.0;
        if scratch {
            self.turn -= 1.0;
        }
        if d.happens(15.0) || scratch && d.unit() < 0.7 {
            let big = if scratch { 0.35 } else { d.unit().powi(7) };
            let hz = d.range(1800.0, 6200.0) * (1.0 - 0.6 * big);
            let level = 0.018 + 0.085 * d.unit().powi(3) + 0.22 * big;
            let pan = d.noise() * 0.3;
            self.ticks
                .add(Ping::new(hz, -10.0, 0.25 + 1.6 * big, level, 0.6, pan));
        }
        let mut out = self.ticks.run(d);
        let n = wide(d);
        let r = self.rumble.1.run(self.rumble.0.run(n[0], 38.0), 55.0) * 0.55;
        for c in 0..2 {
            // toz hışırtısı dönüşle birlikte hafifçe kabarır
            let swing = 1.0 + 0.25 * (self.turn * TAU).sin();
            out[c] += self.dust[c].run(n[c], 3600.0, 0.6) * 0.016 * swing + r;
        }
        out
    }
}

// ---------------------------------------------------------------- kaynak

/// Hepsini birden üreten, hiç bitmeyen ses
pub struct AirSource {
    levels: Arc<Levels>,
    dice: Dice,
    now: [f32; COUNT],
    want: [f32; COUNT],
    tick: u32,
    right: Option<f32>,
    rain: Rain,
    fire: Fire,
    wind: Wind,
    sea: Sea,
    night: Night,
    vinyl: Vinyl,
}

/// Kulakta birbirine yakın dursunlar diye her sesin kendi kazancı
const TRIM: [f32; COUNT] = [1.4, 1.7, 2.0, 1.1, 2.0, 2.2];

impl AirSource {
    pub fn new(levels: Arc<Levels>, seed: u32) -> Self {
        levels.alive.store(true, Relaxed);
        Self {
            levels,
            dice: Dice(seed | 1),
            now: [0.0; COUNT],
            want: [0.0; COUNT],
            tick: 0,
            right: None,
            rain: Rain::new(),
            fire: Fire::new(),
            wind: Wind::new(),
            sea: Sea::new(),
            night: Night::new(),
            vinyl: Vinyl::new(),
        }
    }

    fn read_levels(&mut self) {
        let on = self.levels.open.load(Relaxed);
        for i in 0..COUNT {
            // sürgü kulağa eşit adımlarla gelsin
            self.want[i] = if on {
                self.levels.level(i).powi(2) * TRIM[i]
            } else {
                0.0
            };
        }
        let alive = self.now.iter().chain(&self.want).any(|v| *v > 1e-4);
        self.levels.alive.store(alive, Relaxed);
    }

    fn frame(&mut self) -> [f32; 2] {
        if self.tick == 0 {
            self.read_levels();
        }
        self.tick = (self.tick + 1) % BLOCK;
        let mut out = [0.0f32; 2];
        for i in 0..COUNT {
            // ~0,35 sn'lik yumuşak geçiş
            self.now[i] += (self.want[i] - self.now[i]) * (1.0 / (0.35 * SR));
            if self.now[i] < 1e-5 {
                continue;
            }
            let d = &mut self.dice;
            let v = match Air::ALL[i] {
                Air::Rain => self.rain.run(d),
                Air::Fire => self.fire.run(d),
                Air::Wind => self.wind.run(d),
                Air::Sea => self.sea.run(d),
                Air::Night => self.night.run(d),
                Air::Vinyl => self.vinyl.run(d),
            };
            out[0] += v[0] * self.now[i];
            out[1] += v[1] * self.now[i];
        }
        // üst üste binen tepeler sertçe kesilmesin
        out.map(|v| v / (1.0 + v.abs() * 0.35))
    }
}

impl Iterator for AirSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(r) = self.right.take() {
            return Some(r);
        }
        let [l, r] = self.frame();
        self.right = Some(r);
        Some(l)
    }
}

impl Source for AirSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        RATE
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(a: Air, secs: f32) -> Vec<[f32; 2]> {
        let l = Arc::new(Levels::default());
        l.set_mode(true, true);
        l.follow(false);
        l.set(a, 1.0);
        let mut s = AirSource::new(l, 7);
        // açılış geçişini atla
        for _ in 0..RATE as usize * 2 {
            s.frame();
        }
        (0..(secs * SR) as usize).map(|_| s.frame()).collect()
    }

    fn rms(v: &[[f32; 2]]) -> f32 {
        (v.iter().map(|x| x[0] * x[0]).sum::<f32>() / v.len() as f32).sqrt()
    }

    #[test]
    fn each_sound_is_soft_and_never_clips() {
        for a in Air::ALL {
            let v = render(a, 12.0);
            let peak = v.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(v.iter().flatten().all(|x| x.is_finite()));
            let r = rms(&v);
            println!(
                "{a:?}: rms {:.1} dB, tepe {:.1} dB",
                20.0 * r.log10(),
                20.0 * peak.log10()
            );
            assert!((0.012..0.16).contains(&r), "{a:?} rms {r}");
            assert!(peak < 0.9, "{a:?} tepe {peak}");
            let mean = v.iter().map(|x| x[0]).sum::<f32>() / v.len() as f32;
            assert!(mean.abs() < 0.01, "{a:?} kayma {mean}");
        }
    }

    #[test]
    fn it_fades_out_and_reports_silence() {
        let l = Arc::new(Levels::default());
        assert!(!l.wanted() && l.silent());
        l.set(Air::Rain, 0.6);
        l.follow(true);
        assert!(!l.wanted(), "kapalıyken istenmez");
        l.set_mode(true, false);
        l.follow(false);
        assert!(!l.wanted(), "müzik yokken istenmez");
        l.follow(true);
        assert!(l.wanted());
        let mut s = AirSource::new(l.clone(), 3);
        let mut last = 0.0f32;
        for _ in 0..RATE {
            last = s.frame()[0].abs().max(last);
        }
        assert!(last > 0.01 && !l.silent());
        l.follow(false);
        // birdenbire kesilmez
        let v: Vec<[f32; 2]> = (0..RATE as usize / 10).map(|_| s.frame()).collect();
        assert!(rms(&v) > 0.002);
        for _ in 0..RATE * 6 {
            s.frame();
        }
        assert!(l.silent());
        assert!(s.frame()[0].abs() < 1e-4);
    }

    #[test]
    fn filters_pass_what_they_should() {
        let tone = |hz: f32, f: &mut dyn FnMut(f32) -> f32| {
            let v: Vec<f32> = (0..44_100).map(|i| f((TAU * hz * i as f32 / SR).sin())).collect();
            (v[22_050..].iter().map(|x| x * x).sum::<f32>() / 22_050.0).sqrt() / 0.7071
        };
        let mut b = Band::default();
        assert!((tone(1000.0, &mut |x| b.run(x, 1000.0, 2.0)) - 1.0).abs() < 0.03);
        let mut b = Band::default();
        assert!(tone(100.0, &mut |x| b.run(x, 1000.0, 2.0)) < 0.08);
        let mut l = Low::default();
        assert!(tone(5000.0, &mut |x| l.run(x, 200.0)) < 0.06);
    }
}
