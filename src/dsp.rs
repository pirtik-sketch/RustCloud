//! Rust, dsp.rs, ses efektleri (saf hesap, oyun/ses cihazı gerektirmez, testli):
//! - Stretch: WSOLA ile tonu değiştirmeden tempo değiştirme
//! - Reverb: Freeverb (Jezar) tarzı yankı
//! - Pan8d: "8D" — sesi kafanın etrafında gezdiren eşit güçlü otomatik pan
//! - Resampler: Stretch ile birlikte tempoyu bozmadan ton (transpoze) değiştirir
//! - VocalCut: ortadaki (iki kanalda aynı) vokali kısar, bas ve tizleri korur
//! - Blend: otomatik DJ geçişinde bir parçanın payı (hacim eğrisi ve bas değişimi)
//! - soft_limit: 0 dB'yi aşan sesi çıtırdatmadan yumuşatır
//! Hepsi interleaved f32 örneklerle çalışır.

use std::f32::consts::PI;

// ---------------------------------------------------------------- Stretch (WSOLA)

/// Tonu koruyarak tempo değiştirir. `tempo` > 1 hızlandırır.
pub struct Stretch {
    ch: usize,
    /// pencere (kare) — ~46 ms
    n: usize,
    /// sentez adımı = n/2
    hs: usize,
    /// en iyi hizalama için arama aralığı (± kare)
    delta: usize,
    win: Vec<f32>,
    /// girdi, interleaved; `base` mutlak kare numarası
    input: Vec<f32>,
    base: u64,
    /// sıradaki pencerenin nominal analiz konumu (mutlak kare)
    ana: f64,
    /// bir önceki seçilen pencerenin başlangıcı (mutlak kare), yoksa None
    prev: Option<u64>,
    /// üst üste ekleme tamponu, n kare
    acc: Vec<f32>,
}

impl Stretch {
    pub fn new(channels: u16, rate: u32) -> Self {
        let ch = channels.max(1) as usize;
        let mut n = ((rate as f32 * 0.046) as usize).max(256);
        n += n % 2;
        let hs = n / 2;
        let delta = ((rate as f32 * 0.012) as usize).max(32);
        // periyodik Hann: %50 örtüşmede toplamı 1
        let win = (0..n)
            .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos())
            .collect();
        Self {
            ch,
            n,
            hs,
            delta,
            win,
            input: Vec::new(),
            base: 0,
            ana: 0.0,
            prev: None,
            acc: vec![0.0; n * ch],
        }
    }

    pub fn reset(&mut self) {
        self.input.clear();
        self.base = 0;
        self.ana = 0.0;
        self.prev = None;
        self.acc.iter_mut().for_each(|x| *x = 0.0);
    }

    fn frames(&self) -> u64 {
        self.base + (self.input.len() / self.ch) as u64
    }

    /// Sıradaki çıktı karesinin girdideki yeri (son `reset`ten beri, kare)
    pub fn pos(&self) -> u64 {
        self.ana as u64
    }

    /// Uzatmayı bitir: kalan girdiyi, son pencerenin doğal devamı olarak olduğu gibi ver. Ardından ham sesle
    /// sürdürülürse ek yeri duyulmaz. Verilen ilk karenin girdideki yerini döndürür.
    pub fn finish(&mut self, out: &mut Vec<f32>) -> u64 {
        let from = self.prev.map_or(self.base, |p| p + self.hs as u64);
        let skip = (from - self.base) as usize * self.ch;
        out.extend_from_slice(self.input.get(skip..).unwrap_or_default());
        self.reset();
        from
    }

    /// mutlak karedeki mono değer
    fn mono(&self, frame: u64) -> f32 {
        let i = (frame - self.base) as usize * self.ch;
        let mut s = 0.0;
        for c in 0..self.ch {
            s += self.input[i + c];
        }
        s
    }

    /// `from`dan başlayan yarım pencerenin gücü (dörtte bir örnekle)
    fn energy(&self, from: u64) -> f32 {
        (0..self.hs as u64)
            .step_by(4)
            .map(|k| self.mono(from + k).powi(2))
            .sum()
    }

    /// Girdi ekle, hazır çıktıyı `out`a yaz
    pub fn process(&mut self, inp: &[f32], tempo: f32, out: &mut Vec<f32>) {
        self.input.extend_from_slice(inp);
        let tempo = tempo.clamp(0.25, 4.0) as f64;
        let ha = self.hs as f64 * tempo;
        let (n, hs, delta, ch) = (self.n, self.hs, self.delta as i64, self.ch);
        loop {
            let nominal = self.ana.round() as i64;
            let lo = (nominal - delta).max(self.base as i64);
            let need_end = (nominal + delta) as u64 + n as u64;
            let tmpl_end = self.prev.map_or(0, |p| p + hs as u64 + hs as u64);
            if need_end.max(tmpl_end) > self.frames() {
                break;
            }
            // en iyi başlangıç: önceki pencerenin doğal devamına en çok benzeyen yer
            let start = match self.prev {
                None => nominal.max(self.base as i64) as u64,
                Some(p) => {
                    let tmpl = p + hs as u64;
                    let here = nominal.max(self.base as i64) as u64;
                    // pencerenin ikinci yarısında bir vuruş patlıyorsa tam yerinde kalsın (ek yerini zaten örter);
                    // öbür yerlerde uyum önde, ama nominal yerden uzaklaşmanın da bedeli var
                    let hit = self.energy(here + hs as u64) > 2.5 * self.energy(here) + 1e-6;
                    let stay = if hit { 4.0 } else { 0.6 };
                    let same = self.energy(tmpl).max(1e-9);
                    let mut best = (f32::MIN, here);
                    let mut d = lo;
                    while d <= nominal + delta {
                        let cand = d as u64;
                        let (mut corr, mut e) = (0.0f32, 1e-9f32);
                        let mut k = 0;
                        while k < hs {
                            let y = self.mono(cand + k as u64);
                            corr += self.mono(tmpl + k as u64) * y;
                            e += y * y;
                            k += 4;
                        }
                        let far = (d - nominal) as f32 / delta as f32;
                        let score = corr / (same * e).sqrt() - stay * far * far;
                        if score > best.0 {
                            best = (score, cand);
                        }
                        d += 2;
                    }
                    best.1
                }
            };
            // pencereyi ekle; ilk pencerenin başı kısılmaz ki ham sesten geçiş duyulmasın
            let off = (start - self.base) as usize * ch;
            let first = self.prev.is_none();
            for i in 0..n {
                let w = if first && i < hs { 1.0 } else { self.win[i] };
                for c in 0..ch {
                    self.acc[i * ch + c] += self.input[off + i * ch + c] * w;
                }
            }
            out.extend_from_slice(&self.acc[..hs * ch]);
            self.acc.copy_within(hs * ch.., 0);
            let len = self.acc.len();
            self.acc[len - hs * ch..].iter_mut().for_each(|x| *x = 0.0);
            self.prev = Some(start);
            self.ana += ha;
            // artık gerekmeyen girdiyi at
            let keep_from = (self.ana as i64 - delta).max(0) as u64;
            let keep_from = keep_from.min(start + hs as u64);
            if keep_from > self.base + 4096 {
                let drop = (keep_from - self.base) as usize;
                self.input.drain(..drop * ch);
                self.base = keep_from;
            }
        }
    }
}

// ---------------------------------------------------------------- Reverb (Freeverb)

struct Comb {
    buf: Vec<f32>,
    i: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            i: 0,
            store: 0.0,
        }
    }
    #[inline]
    fn tick(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let y = self.buf[self.i];
        self.store = y * (1.0 - damp) + self.store * damp;
        self.buf[self.i] = x + self.store * feedback;
        self.i = (self.i + 1) % self.buf.len();
        y
    }
}

struct Allpass {
    buf: Vec<f32>,
    i: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            i: 0,
        }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        self.buf[self.i] = x + b * 0.5;
        self.i = (self.i + 1) % self.buf.len();
        b - x
    }
}

const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASSES: [usize; 4] = [556, 441, 341, 225];
const SPREAD: usize = 23;

pub struct Reverb {
    ch: usize,
    combs: [Vec<Comb>; 2],
    alls: [Vec<Allpass>; 2],
}

impl Reverb {
    pub fn new(channels: u16, rate: u32) -> Self {
        let k = rate as f32 / 44_100.0;
        let sc = |n: usize| (n as f32 * k) as usize;
        let side = |spread: usize| {
            (
                COMBS
                    .iter()
                    .map(|&n| Comb::new(sc(n + spread)))
                    .collect::<Vec<_>>(),
                ALLPASSES
                    .iter()
                    .map(|&n| Allpass::new(sc(n + spread)))
                    .collect::<Vec<_>>(),
            )
        };
        let (cl, al) = side(0);
        let (cr, ar) = side(SPREAD);
        Self {
            ch: channels.max(1) as usize,
            combs: [cl, cr],
            alls: [al, ar],
        }
    }

    /// `mix` 0..1 yankı miktarı, `room` 0..1 oda boyutu
    pub fn process(&mut self, buf: &mut [f32], mix: f32, room: f32) {
        if mix <= 0.0 {
            return;
        }
        let feedback = room.clamp(0.0, 1.0) * 0.28 + 0.7;
        let damp = 0.2;
        let wet = mix.clamp(0.0, 1.0) * 1.2;
        let dry = 1.0 - mix.clamp(0.0, 1.0) * 0.4;
        let ch = self.ch;
        for frame in buf.chunks_exact_mut(ch) {
            let input = frame.iter().sum::<f32>() / ch as f32 * 0.015 * 2.0;
            let mut outs = [0.0f32; 2];
            for (side, out) in outs.iter_mut().enumerate() {
                let mut s = 0.0;
                for c in self.combs[side].iter_mut() {
                    s += c.tick(input, feedback, damp);
                }
                for a in self.alls[side].iter_mut() {
                    s = a.tick(s);
                }
                *out = s;
            }
            if ch == 1 {
                frame[0] = frame[0] * dry + (outs[0] + outs[1]) * 0.5 * wet;
            } else {
                frame[0] = frame[0] * dry + outs[0] * wet;
                frame[1] = frame[1] * dry + outs[1] * wet;
            }
        }
    }
}

// ---------------------------------------------------------------- 8D

pub struct Pan8d {
    ch: usize,
    rate: f32,
    phase: f32,
}

impl Pan8d {
    pub fn new(channels: u16, rate: u32) -> Self {
        Self {
            ch: channels.max(1) as usize,
            rate: rate.max(1) as f32,
            phase: 0.0,
        }
    }

    /// `hz` tur/sn (ör. 0.1 = 10 sn'de bir tur); yalnızca stereo
    pub fn process(&mut self, buf: &mut [f32], hz: f32) {
        if hz <= 0.0 || self.ch < 2 {
            return;
        }
        let step = 2.0 * PI * hz / self.rate;
        let ch = self.ch;
        for frame in buf.chunks_exact_mut(ch) {
            let p = self.phase.sin(); // -1 sol … 1 sağ
            let a = (p + 1.0) * PI / 4.0;
            let (gl, gr) = (a.cos(), a.sin());
            // arkadayken (cos < 0) biraz boğuk ve kısık: "kafanın arkasından" hissi
            let back = 1.0 - 0.18 * (1.0 - self.phase.cos()) * 0.5;
            let m = (frame[0] + frame[1]) * 0.5;
            let side = (frame[0] - frame[1]) * 0.5;
            frame[0] = (m * gl * std::f32::consts::SQRT_2 + side * 0.3) * back;
            frame[1] = (m * gr * std::f32::consts::SQRT_2 - side * 0.3) * back;
            self.phase += step;
            if self.phase > 2.0 * PI {
                self.phase -= 2.0 * PI;
            }
        }
    }
}

// ---------------------------------------------------------------- Biquad

/// RBJ alçak/yüksek geçiren (Butterworth)
#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn pass(freq: f32, rate: f32, high: bool) -> Self {
        let w = 2.0 * PI * (freq / rate).clamp(0.0005, 0.49);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / std::f32::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        let k = if high {
            (1.0 + cos) / 2.0
        } else {
            (1.0 - cos) / 2.0
        };
        Self {
            b: [k / a0, if high { -2.0 * k } else { 2.0 * k } / a0, k / a0],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

// ---------------------------------------------------------------- Resampler

/// Akış hâlinde yeniden örnekleme (kübik Hermite). `step` > 1 sesi inceltir ve kısaltır.
/// Stretch ile ters oranda birlikte kullanılınca yalnızca ton değişir.
pub struct Resampler {
    ch: usize,
    rate: f32,
    buf: Vec<f32>,
    /// `buf` içindeki okuma konumu (kare)
    pos: f64,
    /// inceltirken katlanmayı (aliasing) önleyen süzgeç, kanal başına iki kademe
    lp: Vec<[Biquad; 2]>,
    lp_step: f64,
}

impl Resampler {
    pub fn new(channels: u16, rate: u32) -> Self {
        let mut r = Self {
            ch: channels.max(1) as usize,
            rate: rate.max(1) as f32,
            buf: Vec::new(),
            pos: 1.0,
            lp: Vec::new(),
            lp_step: 1.0,
        };
        r.reset();
        r
    }

    pub fn reset(&mut self) {
        self.buf.clear();
        self.buf.resize(self.ch, 0.0); // ilk karenin solundaki komşu
        self.pos = 1.0;
        self.lp.clear();
        self.lp_step = 1.0;
    }

    pub fn process(&mut self, inp: &[f32], step: f64, out: &mut Vec<f32>) {
        let ch = self.ch;
        let step = step.clamp(0.25, 4.0);
        if step > 1.01 {
            if (step - self.lp_step).abs() > 0.001 || self.lp.is_empty() {
                let f = Biquad::pass(self.rate * 0.45 / step as f32, self.rate, false);
                self.lp = vec![[f; 2]; ch];
                self.lp_step = step;
            }
            for frame in inp.chunks_exact(ch) {
                for (c, x) in frame.iter().enumerate() {
                    let y = self.lp[c][0].tick(*x);
                    self.buf.push(self.lp[c][1].tick(y));
                }
            }
        } else {
            self.buf.extend_from_slice(inp);
        }
        let frames = self.buf.len() / ch;
        while (self.pos as usize) + 2 < frames {
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;
            for c in 0..ch {
                let at = |k: usize| self.buf[k * ch + c];
                let (a, b, d, e) = (at(i - 1), at(i), at(i + 1), at(i + 2));
                let (m0, m1) = ((d - a) * 0.5, (e - b) * 0.5);
                let (f2, f3) = (f * f, f * f * f);
                out.push(
                    b * (2.0 * f3 - 3.0 * f2 + 1.0)
                        + m0 * (f3 - 2.0 * f2 + f)
                        + d * (3.0 * f2 - 2.0 * f3)
                        + m1 * (f3 - f2),
                );
            }
            self.pos += step;
        }
        // kullanılmış kareleri at, soldaki komşu kalsın
        let drop = (self.pos as usize)
            .saturating_sub(1)
            .min(frames.saturating_sub(1));
        if drop > 0 {
            self.buf.drain(..drop * ch);
            self.pos -= drop as f64;
        }
    }
}

// ---------------------------------------------------------------- VocalCut

/// Ortadaki vokali kısar. Yapay zekâ ile ayırma değildir: vokal çoğu kayıtta iki kanalda aynı olduğu için
/// orta kanalın ses bandı azaltılır; bas (180 Hz altı) ve tizler (7 kHz üstü) yerinde kalır.
pub struct VocalCut {
    ch: usize,
    low: [Biquad; 2],
    high: [Biquad; 2],
}

impl VocalCut {
    pub fn new(channels: u16, rate: u32) -> Self {
        let r = rate.max(1) as f32;
        Self {
            ch: channels.max(1) as usize,
            low: [Biquad::pass(180.0, r, false); 2],
            high: [Biquad::pass(7000.0, r, true); 2],
        }
    }

    /// `amount` 0..1; mono kayıtta etkisizdir
    pub fn process(&mut self, buf: &mut [f32], amount: f32) {
        if amount <= 0.0 || self.ch < 2 {
            return;
        }
        let k = amount.clamp(0.0, 1.0);
        for frame in buf.chunks_exact_mut(self.ch) {
            let mid = (frame[0] + frame[1]) * 0.5;
            let side = (frame[0] - frame[1]) * 0.5;
            let l = self.low[0].tick(mid);
            let l = self.low[1].tick(l);
            let h = self.high[0].tick(mid);
            let h = self.high[1].tick(h);
            let m = mid * (1.0 - k) + (l + h) * k;
            let s = side * (1.0 + 0.35 * k); // ortası boşalan sesin gücünü biraz geri ver
            frame[0] = m + s;
            frame[1] = m - s;
        }
    }
}

// ---------------------------------------------------------------- otomatik DJ geçişi

/// Bir parçanın geçişteki payı; zamanlar o parçanın kendi saniyesi
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    /// yeni parça mı (sesi açılan), eski mi (kısılan)
    pub incoming: bool,
    pub at: f64,
    pub len: f64,
    /// basın el değiştirdiği yer ve ne kadar sürdüğü (geçişin oranı); yoksa bas da öbür seslerle birlikte geçer
    pub swap: Option<(f32, f32)>,
}

impl Lane {
    /// Geçişin neresindeyiz, 0..1
    fn part(&self, t: f64) -> f32 {
        ((t - self.at) / self.len.max(0.01)).clamp(0.0, 1.0) as f32
    }

    /// (bas, öbür sesler) kazançları
    fn gains(&self, x: f32) -> (f32, f32) {
        // eşit güç: iki parçanın toplam gücü hep aynı
        let side = |x: f32| {
            let a = x.clamp(0.0, 1.0) * PI / 2.0;
            if self.incoming {
                a.sin()
            } else {
                a.cos()
            }
        };
        let hump = (PI * x).sin();
        let Some((at, width)) = self.swap else {
            let g = side(x) * (1.0 - 0.1 * hump);
            return (g, g);
        };
        // vuruşlar üst üsteyken iki parça bir süre birlikte duyulur: yenisi erken açılır, eskisi geç kısılır;
        // o arada toplam şişmesin diye ikisi de bir tık kısık
        let high = if self.incoming {
            side(x / 0.7)
        } else {
            side((x - 0.3) / 0.7)
        };
        let low = side((x - at) / width.max(0.001) + 0.5);
        let dip = 1.0 - 0.2 * hump;
        (low * (1.0 - 0.1 * hump), high * dip)
    }
}

/// Bası ayrı kısabilen hacim eğrisi. Ayırma Linkwitz-Riley (24 dB/oktav): bas gerçekten gider, ama toplam sesin
/// fazını biraz çevirir; geçişe girerken ve çıkarken ham sesle 50 ms'de karışır ki ek yeri duyulmasın.
pub struct Blend {
    ch: usize,
    pass: [Biquad; 2],
    /// kanal başına: alçak geçiren × 2, yüksek geçiren × 2
    split: Vec<[Biquad; 4]>,
    on: bool,
}

/// Bas ile öbür seslerin ayrıldığı yer
const SPLIT_HZ: f32 = 180.0;
/// Ham sesten ayrılmış sese geçiş (sn)
const EASE: f64 = 0.05;

impl Blend {
    pub fn new(channels: u16, rate: u32) -> Self {
        let r = rate.max(1) as f32;
        Self {
            ch: channels.max(1) as usize,
            pass: [Biquad::pass(SPLIT_HZ, r, false), Biquad::pass(SPLIT_HZ, r, true)],
            split: Vec::new(),
            on: false,
        }
    }

    /// `at`: ilk karenin parçadaki saniyesi, `step`: kare başına kaç saniye
    pub fn process(&mut self, buf: &mut [f32], lane: &Lane, at: f64, step: f64) {
        const STEP: usize = 32;
        let frames = buf.len() / self.ch;
        let (a, b) = (lane.part(at), lane.part(at + step * frames as f64));
        // geçişten önceki eski parça ve geçişten sonraki yeni parça olduğu gibi kalır
        if (!lane.incoming && b <= 0.0) || (lane.incoming && a >= 1.0) {
            self.on = false;
            return;
        }
        if !self.on {
            self.on = true;
            let [lo, hi] = self.pass;
            self.split = vec![[lo, lo, hi, hi]; self.ch];
        }
        // ayrılmış sesin payı
        let wet = |t: f64| match (lane.swap, lane.incoming) {
            (None, _) => 0.0,
            (_, false) => ((t - lane.at) / EASE).clamp(0.0, 1.0) as f32,
            (_, true) => ((lane.at + lane.len - t) / EASE).clamp(0.0, 1.0) as f32,
        };
        let mut before = (lane.gains(a), wet(at));
        for (k, part) in buf.chunks_mut(STEP * self.ch).enumerate() {
            let n = part.len() / self.ch;
            let t = at + step * (k * STEP + n) as f64;
            let after = (lane.gains(lane.part(t)), wet(t));
            let ((l0, h0), w0) = before;
            let ((l1, h1), w1) = after;
            for (i, frame) in part.chunks_exact_mut(self.ch).enumerate() {
                let f = i as f32 / n as f32;
                let (gl, gh, w) = (l0 + (l1 - l0) * f, h0 + (h1 - h0) * f, w0 + (w1 - w0) * f);
                for (x, [lo1, lo2, hi1, hi2]) in frame.iter_mut().zip(&mut self.split) {
                    let mut y = *x * gh * (1.0 - w);
                    if lane.swap.is_some() {
                        let low = lo2.tick(lo1.tick(*x));
                        let high = hi2.tick(hi1.tick(*x));
                        // faz dönünce tepeler yükselebilir: parça kendi payını aşmasın ki toplam taşmasın
                        let top = gl.max(gh).max(1e-6);
                        y += soft_limit((low * gl + high * gh) / top) * top * w;
                    }
                    *x = y;
                }
            }
            before = after;
        }
    }
}

// ---------------------------------------------------------------- sınırlayıcı

/// 0,85'e kadar dokunmaz, üstünü 1'e yaklaşan yumuşak bir eğriyle sıkıştırır
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    const T: f32 = 0.85;
    let a = x.abs();
    if a <= T {
        return x;
    }
    let over = (a - T) / (1.0 - T);
    (T + (1.0 - T) * (1.0 - (-over).exp())).copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frames: usize, ch: usize, hz: f32, rate: f32) -> Vec<f32> {
        let mut v = Vec::with_capacity(frames * ch);
        for i in 0..frames {
            let s = (2.0 * PI * hz * i as f32 / rate).sin() * 0.5;
            for _ in 0..ch {
                v.push(s);
            }
        }
        v
    }

    fn stretch_len(tempo: f32) -> f32 {
        let rate = 44_100;
        let input = sine(rate as usize * 4, 2, 440.0, rate as f32);
        let mut st = Stretch::new(2, rate);
        let mut out = Vec::new();
        for chunk in input.chunks(2048) {
            st.process(chunk, tempo, &mut out);
        }
        (out.len() / 2) as f32 / (input.len() / 2) as f32
    }

    #[test]
    fn stretch_changes_length_by_tempo() {
        for tempo in [0.8f32, 1.0, 1.25, 1.5] {
            let r = stretch_len(tempo);
            let want = 1.0 / tempo;
            assert!(
                (r - want).abs() < 0.05,
                "tempo {tempo}: oran {r}, beklenen {want}"
            );
        }
    }

    /// Uzatmaya girip çıkmak duyulmaz: ek yerlerinde sıçrama yok, ne örnek kaybolur ne tekrarlanır
    #[test]
    fn stretch_starts_and_stops_seamlessly() {
        let rate = 44_100;
        let input = sine(rate as usize * 3, 2, 220.0, rate as f32);
        let step = 2.0 * PI * 220.0 / rate as f32 * 0.5; // sinüsün bir karedeki en büyük değişimi
        for tempo in [0.95f32, 1.0, 1.06] {
            let mut st = Stretch::new(2, rate);
            let mut out = input[..2 * 1000].to_vec();
            for c in input[2 * 1000..2 * 80_000].chunks(2048) {
                st.process(c, tempo, &mut out);
            }
            let made = out.len() / 2 - 1000;
            let from = st.finish(&mut out);
            // verilen kare sayısı tempo ile uyumlu ve kalan girdi eksiksiz
            assert!(
                (from as f32 - made as f32 * tempo).abs() < 700.0,
                "{tempo}: {from} / {made}"
            );
            assert_eq!(out.len() / 2 - 1000 - made, 79_000 - from as usize);
            out.extend_from_slice(&input[2 * 80_000..]);
            let jump = out
                .chunks_exact(2)
                .collect::<Vec<_>>()
                .windows(2)
                .map(|w| (w[1][0] - w[0][0]).abs())
                .fold(0.0, f32::max);
            assert!(
                jump < step * 1.6,
                "{tempo}: sıçrama {jump}, beklenen en çok {step}"
            );
        }
    }

    fn lanes(swap: Option<(f32, f32)>) -> [Lane; 2] {
        [false, true].map(|incoming| Lane {
            incoming,
            at: 1.0,
            len: 2.0,
            swap,
        })
    }

    #[test]
    fn blend_leaves_the_rest_of_the_track_alone() {
        let orig = sine(44_100, 2, 300.0, 44_100.0);
        let run = |lane: &Lane, at: f64| {
            let mut v = orig.clone();
            let mut b = Blend::new(2, 44_100);
            for (i, c) in v.chunks_mut(2048).enumerate() {
                b.process(c, lane, at + i as f64 * 1024.0 / 44_100.0, 1.0 / 44_100.0);
            }
            v
        };
        for swap in [None, Some((0.5, 0.1))] {
            let [out, inn] = lanes(swap);
            assert_eq!(run(&out, 0.0), orig); // geçişten önce
            assert_eq!(run(&inn, 3.0), orig); // geçişten sonra
            assert!(run(&out, 3.0).iter().all(|x| x.abs() < 1e-6)); // eski parça sustu
            assert!(run(&inn, 0.0).iter().all(|x| x.abs() < 1e-6)); // yenisi daha başlamadı
        }
    }

    /// Ayırma süzgeci devreye girip çıkarken sıçrama olmaz
    #[test]
    fn blend_enters_and_leaves_without_a_click() {
        for hz in [60.0f32, 180.0, 900.0] {
            let rate = 44_100;
            let step = 2.0 * PI * hz / rate as f32 * 0.5;
            for lane in lanes(Some((0.5, 0.1))) {
                let mut v = sine(rate as usize * 4, 1, hz, rate as f32);
                let mut b = Blend::new(1, rate);
                for (i, c) in v.chunks_mut(1024).enumerate() {
                    b.process(c, &lane, i as f64 * 1024.0 / rate as f64, 1.0 / rate as f64);
                }
                let jump = v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
                assert!(jump < step * 1.25, "{hz} Hz {}: {jump} / {step}", lane.incoming);
            }
        }
    }

    #[test]
    fn blend_swaps_the_bass_in_the_middle() {
        let level = |hz: f32, lane: &Lane, at: f64| {
            let mut v = sine(4410, 2, hz, 44_100.0);
            Blend::new(2, 44_100).process(&mut v, lane, at, 0.0);
            (v[2000..].iter().map(|x| x * x).sum::<f32>() / (v.len() - 2000) as f32).sqrt() / 0.5
                * 2f32.sqrt()
        };
        let [out, inn] = lanes(Some((0.5, 0.1)));
        // çeyrekte bas hâlâ eskide, dörtte üçte yenide
        assert!(level(50.0, &out, 1.5) > 0.85 && level(50.0, &inn, 1.5) < 0.05);
        assert!(level(50.0, &out, 2.5) < 0.05 && level(50.0, &inn, 2.5) > 0.85);
        // tizler ortada eşit; toplam güç her yerde bire yakın
        let (a, b) = (level(4000.0, &out, 2.0), level(4000.0, &inn, 2.0));
        assert!((a - b).abs() < 0.02);
        for k in 1..10 {
            let t = 1.0 + k as f64 * 0.2;
            let p = level(4000.0, &out, t).powi(2) + level(4000.0, &inn, t).powi(2);
            assert!((0.7..1.35).contains(&p), "{t}: {p}");
        }
        // bas değişimi olmadan bas da öbür seslerle gider
        let [out, _] = lanes(None);
        assert!((level(50.0, &out, 2.0) - level(4000.0, &out, 2.0)).abs() < 0.06);
    }

    #[test]
    fn stretch_keeps_pitch_and_level() {
        let rate = 44_100;
        let input = sine(rate as usize * 2, 1, 440.0, rate as f32);
        let mut st = Stretch::new(1, rate);
        let mut out = Vec::new();
        for chunk in input.chunks(1024) {
            st.process(chunk, 1.25, &mut out);
        }
        // baştaki pencere dolumunu atla; sıfır geçişlerinden frekans ≈ 440 Hz kalmalı
        let body = &out[4096..out.len() - 4096];
        let crossings = body.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let hz = crossings as f32 / (body.len() as f32 / rate as f32);
        assert!((hz - 440.0).abs() < 15.0, "frekans {hz}");
        let peak = body.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.35 && peak < 0.65, "tepe {peak}");
    }

    #[test]
    fn reverb_off_is_identity_and_on_is_finite() {
        let mut r = Reverb::new(2, 44_100);
        let mut a = sine(4410, 2, 220.0, 44_100.0);
        let orig = a.clone();
        r.process(&mut a, 0.0, 0.5);
        assert_eq!(a, orig);
        r.process(&mut a, 0.6, 0.8);
        assert!(a.iter().all(|x| x.is_finite() && x.abs() < 4.0));
    }

    #[test]
    fn pan8d_moves_between_ears() {
        let mut p = Pan8d::new(2, 1000);
        let mut buf = vec![0.5f32; 2 * 1000]; // 1 sn
        p.process(&mut buf, 1.0); // 1 tur/sn
        let l_at = |i: usize| buf[i * 2];
        let r_at = |i: usize| buf[i * 2 + 1];
        // çeyrek turda sağda, üç çeyrekte solda
        assert!(r_at(250) > l_at(250) * 3.0);
        assert!(l_at(750) > r_at(750) * 3.0);
    }

    /// Sıfır geçişlerinden frekans (ilk kanal)
    fn freq(v: &[f32], ch: usize, rate: f32) -> f32 {
        let m: Vec<f32> = v.iter().step_by(ch).copied().collect();
        let body = &m[8192..m.len() - 8192];
        let n = body.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        n as f32 / (body.len() as f32 / rate)
    }

    #[test]
    fn transpose_changes_pitch_not_length() {
        let rate = 44_100;
        let input = sine(rate as usize * 4, 2, 440.0, rate as f32);
        for semi in [-5.0f32, 3.0, 7.0] {
            let r = 2f64.powf(semi as f64 / 12.0);
            let (mut st, mut rs) = (Stretch::new(2, rate), Resampler::new(2, rate));
            let (mut mid, mut out) = (Vec::new(), Vec::new());
            for chunk in input.chunks(2048) {
                mid.clear();
                st.process(chunk, (1.0 / r) as f32, &mut mid);
                rs.process(&mid, r, &mut out);
            }
            let len = out.len() as f32 / input.len() as f32;
            assert!((len - 1.0).abs() < 0.05, "{semi}: uzunluk oranı {len}");
            let f = freq(&out, 2, rate as f32);
            let want = 440.0 * r as f32;
            assert!((f - want).abs() < want * 0.03, "{semi}: {f} Hz, beklenen {want}");
            assert!(out.iter().all(|x| x.is_finite() && x.abs() < 1.0));
        }
    }

    #[test]
    fn resampler_chunking_does_not_matter() {
        let input = sine(20_000, 1, 300.0, 44_100.0);
        let run = |n: usize| {
            let mut r = Resampler::new(1, 44_100);
            let mut out = Vec::new();
            for c in input.chunks(n) {
                r.process(c, 1.3, &mut out);
            }
            out
        };
        let (a, b) = (run(20_000), run(37));
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-3));
    }

    #[test]
    fn vocal_cut_removes_centre_band_only() {
        let rate = 44_100.0;
        let rms = |v: &[f32]| (v[8000..].iter().map(|x| x * x).sum::<f32>() / (v.len() - 8000) as f32).sqrt();
        // ortadaki 1 kHz (vokal bandı) neredeyse yok olur
        let mut centre = sine(44_100, 2, 1000.0, rate);
        let before = rms(&centre);
        VocalCut::new(2, 44_100).process(&mut centre, 1.0);
        assert!(rms(&centre) < before * 0.1);
        // ortadaki 60 Hz bas ve yanlardaki ses kalır
        let mut bass = sine(44_100, 2, 60.0, rate);
        VocalCut::new(2, 44_100).process(&mut bass, 1.0);
        assert!(rms(&bass) > before * 0.8);
        let mut side = sine(44_100, 2, 1000.0, rate);
        side.chunks_exact_mut(2).for_each(|f| f[1] = -f[1]);
        VocalCut::new(2, 44_100).process(&mut side, 1.0);
        assert!(rms(&side) > before);
        // kapalıyken birebir aynı
        let orig = sine(1000, 2, 500.0, rate);
        let mut same = orig.clone();
        VocalCut::new(2, 44_100).process(&mut same, 0.0);
        assert_eq!(orig, same);
    }

    #[test]
    fn limiter_is_transparent_below_and_bounded_above() {
        assert_eq!(soft_limit(0.5), 0.5);
        assert_eq!(soft_limit(-0.85), -0.85);
        let mut last = 0.0;
        for i in 0..400 {
            let y = soft_limit(i as f32 / 100.0);
            assert!(y >= last && y <= 1.0);
            last = y;
        }
        assert_eq!(soft_limit(-3.0), -soft_limit(3.0));
    }
}
