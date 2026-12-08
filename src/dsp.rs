//! Rust, dsp.rs, ses efektleri (saf hesap, oyun/ses cihazı gerektirmez, testli):
//! - Stretch: WSOLA ile tonu değiştirmeden tempo değiştirme
//! - Reverb: Freeverb (Jezar) tarzı yankı
//! - Pan8d: "8D" — sesi kafanın etrafında gezdiren eşit güçlü otomatik pan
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

    /// mutlak karedeki mono değer
    fn mono(&self, frame: u64) -> f32 {
        let i = (frame - self.base) as usize * self.ch;
        let mut s = 0.0;
        for c in 0..self.ch {
            s += self.input[i + c];
        }
        s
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
                    let mut best = (f32::MIN, nominal.max(lo) as u64);
                    let mut d = lo;
                    while d <= nominal + delta {
                        let cand = d as u64;
                        let mut corr = 0.0f32;
                        let mut k = 0;
                        while k < hs {
                            corr += self.mono(tmpl + k as u64) * self.mono(cand + k as u64);
                            k += 4;
                        }
                        if corr > best.0 {
                            best = (corr, cand);
                        }
                        d += 2;
                    }
                    best.1
                }
            };
            // pencereyi ekle
            let off = (start - self.base) as usize * ch;
            for i in 0..n {
                let w = self.win[i];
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
}
