//! Rust, scratch.rs, plağı elle çevirmek — tutulan plağın sesi: elin çevresindeki birkaç saniye çözülür, elin hızıyla
//! ileri ya da geri okunur. El durunca ses de durur.

use rodio::source::SeekError;
use rodio::Source;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const RATE: u32 = 44_100;
/// Çözülen bölüm: elin bu kadar gerisi ve ilerisi, sn
const AROUND: f64 = 9.0;
/// Bölümün kenarına bu kadar kalınca yenisi çözülür, sn
const EDGE: f64 = 4.0;
/// Okunan yer ele yayla bağlı gibidir: saniyede aradaki farkın bu kadar katı hızla koşar
const PULL: f64 = 20.0;
/// El bundan ileri kaçarsa okunan yer peşinden sıçrar, sn
const SLACK: f64 = 0.9;
const TOP_SPEED: f64 = 9.0;

struct Part {
    from: f64,
    rate: f64,
    data: Vec<f32>,
}

impl Part {
    fn end(&self) -> f64 {
        self.from + self.data.len() as f64 / self.rate
    }

    fn at(&self, sec: f64) -> f32 {
        let x = (sec - self.from) * self.rate;
        if x < 0.0 {
            return 0.0;
        }
        let (i, f) = (x as usize, x.fract() as f32);
        match (self.data.get(i), self.data.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * f,
            _ => 0.0,
        }
    }
}

/// Arayüz (el), ses thread'i ve çözücü arasında paylaşılır
pub struct Scratch {
    /// elin parçadaki yeri, sn (f64 bitleri)
    hand: AtomicU64,
    part: Mutex<Option<Arc<Part>>>,
    busy: AtomicBool,
    /// en son nerenin çözülmesi istendi, sn (f64 bitleri)
    asked: AtomicU64,
}

impl Scratch {
    pub fn new(at: f64) -> Arc<Self> {
        Arc::new(Self {
            hand: AtomicU64::new(at.to_bits()),
            part: Mutex::new(None),
            busy: AtomicBool::new(false),
            asked: AtomicU64::new(f64::NEG_INFINITY.to_bits()),
        })
    }

    pub fn hand(&self) -> f64 {
        f64::from_bits(self.hand.load(Relaxed))
    }

    pub fn move_to(&self, sec: f64) {
        self.hand.store(sec.max(0.0).to_bits(), Relaxed);
    }

    /// Yeni bölüm gerekiyorsa çözme işini üstlen (true dönerse `load` çağrılmalı)
    pub fn wants_part(&self) -> bool {
        let at = self.hand();
        let fine = |p: &Arc<Part>| (at > p.from + EDGE || p.from <= 0.0) && at < p.end() - EDGE;
        if self.part.lock().unwrap().as_ref().is_some_and(fine) {
            return false;
        }
        // parçanın sonunda ileri yoktur: aynı yer durmadan yeniden çözülmesin
        let near = (at - f64::from_bits(self.asked.load(Relaxed))).abs() < 1.0;
        if near || self.busy.swap(true, Relaxed) {
            return false;
        }
        self.asked.store(at.to_bits(), Relaxed);
        true
    }

    pub fn load(&self, data: &Arc<[u8]>) {
        let from = (self.hand() - AROUND).max(0.0);
        if let Some((data, rate, from)) = crate::audio::decode_part(data, from, AROUND * 2.0) {
            let part = Part {
                from,
                rate: rate.max(1) as f64,
                data,
            };
            *self.part.lock().unwrap() = Some(Arc::new(part));
        }
        self.busy.store(false, Relaxed);
    }
}

pub struct ScratchSource {
    s: Arc<Scratch>,
    part: Option<Arc<Part>>,
    hand: f64,
    pos: f64,
    speed: f64,
    level: f32,
    n: u32,
}

impl ScratchSource {
    pub fn new(s: Arc<Scratch>) -> Self {
        let at = s.hand();
        Self {
            s,
            part: None,
            hand: at,
            pos: at,
            speed: 0.0,
            level: 0.0,
            n: 0,
        }
    }

    fn step(&mut self) -> f32 {
        if self.n % 128 == 0 {
            self.hand = self.s.hand();
            if let Ok(p) = self.s.part.try_lock() {
                self.part.clone_from(&p);
            }
        }
        self.n = self.n.wrapping_add(1);
        let mut gap = self.hand - self.pos;
        if gap.abs() > SLACK {
            self.pos = self.hand - SLACK * gap.signum();
            gap = self.hand - self.pos;
        }
        let want = (gap * PULL).clamp(-TOP_SPEED, TOP_SPEED);
        self.speed += (want - self.speed) * 0.004;
        self.pos += self.speed / RATE as f64;
        // el durunca ses de susar; çok hızlı çevirince cızırtı kulağı tırmalamasın
        let v = self.speed.abs() as f32;
        let loud = (v * 4.0).min(1.0) / (1.0 + (v - 2.0).max(0.0) * 0.3);
        self.level += (loud - self.level) * 0.004;
        self.part.as_ref().map_or(0.0, |p| p.at(self.pos)) * self.level
    }
}

impl Iterator for ScratchSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        Some(self.step())
    }
}

impl Source for ScratchSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        1
    }
    fn sample_rate(&self) -> u32 {
        RATE
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
    fn try_seek(&mut self, _: Duration) -> Result<(), SeekError> {
        Err(SeekError::NotSupported {
            underlying_source: "ScratchSource",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 440 Hz'lik 20 sn; 10. saniyede tutulmuş plak
    fn held() -> (Arc<Scratch>, ScratchSource) {
        let s = Scratch::new(10.0);
        let data = (0..RATE * 20)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5)
            .collect();
        *s.part.lock().unwrap() = Some(Arc::new(Part {
            from: 0.0,
            rate: RATE as f64,
            data,
        }));
        let src = ScratchSource::new(s.clone());
        (s, src)
    }

    /// Eli `v` hızıyla `secs` boyunca çevir → çıkan sesin frekansı ve tepesi
    fn turn(s: &Scratch, src: &mut ScratchSource, v: f64, secs: f64) -> (f32, f32) {
        let (from, n) = (s.hand(), (secs * RATE as f64) as usize);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            if i % 735 == 0 {
                s.move_to(from + v * i as f64 / RATE as f64); // saniyede 60 kare
            }
            out.extend(src.next());
        }
        let tail = &out[n / 2..];
        let ups = tail.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let top = tail.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        (ups as f32 / (tail.len() as f32 / RATE as f32), top)
    }

    #[test]
    fn the_record_sounds_at_the_speed_of_the_hand() {
        let (s, mut src) = held();
        let (hz, top) = turn(&s, &mut src, 1.0, 1.0);
        assert!((hz - 440.0).abs() < 12.0 && top > 0.45, "{hz} {top}");
        let (hz, _) = turn(&s, &mut src, 2.0, 0.8);
        assert!((hz - 880.0).abs() < 25.0, "{hz}");
        // geriye: aynı ses tersten
        let at = src.pos;
        let (hz, top) = turn(&s, &mut src, -1.0, 1.0);
        assert!((hz - 440.0).abs() < 12.0 && top > 0.4, "{hz} {top}");
        assert!(src.pos < at - 0.8);
        // tutunca susar
        let (_, top) = turn(&s, &mut src, 0.0, 0.8);
        assert!(top < 0.01, "{top}");
        // çok hızlı çevirince okunan yer elden kopmaz
        turn(&s, &mut src, 30.0, 0.2);
        assert!((s.hand() - src.pos).abs() <= SLACK + 0.01);
    }

    #[test]
    fn asks_for_the_next_part_in_time() {
        let (s, _) = held();
        assert!(!s.wants_part());
        s.move_to(1.0); // parçanın başı: gerisi zaten yok
        assert!(!s.wants_part());
        s.move_to(17.0);
        assert!(s.wants_part());
        assert!(!s.wants_part()); // çözülürken bir daha istenmez
        let empty = Scratch::new(5.0);
        assert!(empty.wants_part());
        assert_eq!(ScratchSource::new(empty).next(), Some(0.0));
    }
}
