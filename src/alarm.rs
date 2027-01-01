//! Rust, alarm.rs, "Müzikle uyan" — çalar saatin ayarı ve takvimi; internet yokken çalınacak hafif çan sesleri.
//! Bütün saatler yerel saattir (stats::local_now).

use crate::ambience::RATE;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

const DAY: i64 = 86_400;
/// Bilgisayar geç açıldıysa ya da uyandıysa bu kadar gecikmeyle yine çalar
const LATE: i64 = 30 * 60;
/// Ertelemenin uzunluğu
pub const SNOOZE: i64 = 10 * 60;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wake {
    #[default]
    Likes,
    /// kaldığın sıradan devam
    Queue,
    List(u64),
    /// bilgisayardaki dosyalar
    Files,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarm {
    pub on: bool,
    /// günün kaçıncı dakikası
    pub at: u32,
    /// bit 0 pazartesi … bit 6 pazar; 0 = yalnızca bir kez
    pub days: u8,
    pub source: Wake,
    /// sesin yükselme süresi, dk
    pub ramp: u32,
    /// ulaşacağı ses, 0..1
    pub volume: f32,
    /// bir sonraki çalış (yerel saat, sn); 0 = hesaplanmadı
    pub next: i64,
}

impl Default for Alarm {
    fn default() -> Self {
        Self {
            on: false,
            at: 7 * 60 + 30,
            days: 0,
            source: Wake::default(),
            ramp: 5,
            volume: 0.7,
            next: 0,
        }
    }
}

/// Vakit gelmiş mi
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Due {
    No,
    Ring,
    /// çok geç kalındı: çalma, sonrakine bak
    Missed,
}

pub fn due(next: i64, now: i64) -> Due {
    match now - next {
        d if d < 0 => Due::No,
        d if d <= LATE => Due::Ring,
        _ => Due::Missed,
    }
}

impl Alarm {
    /// `now`dan sonraki ilk çalış
    pub fn after(&self, now: i64) -> i64 {
        let today = now.div_euclid(DAY);
        (0..8)
            .map(|k| today + k)
            // 1970-01-01 perşembeydi
            .filter(|d| self.days == 0 || self.days >> (d + 3).rem_euclid(7) & 1 == 1)
            .map(|d| d * DAY + self.at as i64 * 60)
            .find(|t| *t > now)
            .unwrap_or(now + DAY)
    }

    /// Ayar değişti ya da açıldı
    pub fn plan(&mut self, now: i64) {
        self.next = if self.on { self.after(now) } else { 0 };
    }

    /// Çaldı ya da kaçırıldı: günleri varsa sonrakine geç, yoksa kapan
    pub fn done(&mut self, now: i64) {
        self.on &= self.days != 0;
        self.plan(now);
    }

    pub fn sanitize(&mut self) {
        self.at = self.at.min(24 * 60 - 1);
        self.days &= 0x7f;
        self.ramp = self.ramp.min(30);
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(0.1, 1.0)
        } else {
            0.7
        };
        if self.on && self.next == 0 {
            self.on = false;
        }
    }
}

/// Yükselen ses: `t` saniye sonra hedefin ne kadarı (0..1). Baştan duyulur, sonra eşit adımlarla artar
pub fn ramp(t: f32, secs: f32) -> f32 {
    if secs <= 0.0 {
        return 1.0;
    }
    let k = (t / secs).clamp(0.0, 1.0);
    0.12 + 0.88 * k * k * (3.0 - 2.0 * k)
}

/// "7 saat 12 dk"
pub fn left_text(secs: i64) -> String {
    let m = (secs.max(0) + 59) / 60;
    match (m / 1440, m / 60 % 24, m % 60) {
        (0, 0, m) => tf!("{} dk", "{} min", m),
        (0, h, 0) => tf!("{} saat", "{} h", h),
        (0, h, m) => tf!("{} saat {} dk", "{} h {} min", h, m),
        (d, h, _) => tf!("{} gün {} saat", "{} d {} h", d, h),
    }
}

// ---------------------------------------------------------------- çanlar

/// Yumuşak çanlar: müzik çalınamazsa (internet yok) alarm sessiz kalmasın
pub struct Bells {
    on: Arc<AtomicBool>,
    seed: u32,
    /// (faz, adım, düzey)
    notes: [[(f32, f32, f32); 3]; 6],
    next: usize,
    wait: u32,
    out: Option<f32>,
}

impl Bells {
    pub fn new(on: Arc<AtomicBool>) -> Self {
        Self {
            on,
            seed: 0x51f1_5e37,
            notes: [[(0.0, 0.0, 0.0); 3]; 6],
            next: 0,
            wait: 1,
            out: None,
        }
    }

    fn dice(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    fn strike(&mut self) {
        // do majör pentatonik: hangi sırayla gelse kulağa hoş gelir
        const SCALE: [f32; 7] = [523.25, 587.33, 659.26, 783.99, 880.0, 1046.5, 1174.66];
        let hz = SCALE[(self.dice() * 6.99) as usize];
        let loud = 0.10 + 0.07 * self.dice();
        // çanın kısmi sesleri tam katlarda değildir
        self.notes[self.next] =
            [(1.0, 1.0), (2.76, 0.38), (5.4, 0.13)].map(|(k, a)| (0.0, TAU * hz * k / RATE as f32, loud * a));
        self.next = (self.next + 1) % self.notes.len();
        self.wait = ((0.45 + 0.75 * self.dice()) * RATE as f32) as u32;
    }

    fn frame(&mut self) -> f32 {
        self.wait -= 1;
        if self.wait == 0 {
            self.strike();
        }
        let mut v = 0.0;
        for n in &mut self.notes {
            for (i, (phase, step, level)) in n.iter_mut().enumerate() {
                if *level > 1e-5 {
                    *phase = (*phase + *step) % TAU;
                    v += phase.sin() * *level;
                    // tizler daha çabuk söner
                    let life = [2.2, 1.1, 0.5][i] * RATE as f32;
                    *level *= 1.0 - 1.0 / life;
                }
            }
        }
        v
    }
}

impl Iterator for Bells {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(v) = self.out.take() {
            return Some(v);
        }
        if !self.on.load(Relaxed) {
            return None;
        }
        let v = self.frame();
        self.out = Some(v);
        Some(v)
    }
}

impl Source for Bells {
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

/// Odak turunun sesi
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tune {
    /// inen notalar: mola
    Rest,
    /// çıkan notalar: yeniden başla
    Work,
    /// dört nota: hepsi bitti
    Done,
}

/// Kısa, yumuşak birkaç nota
pub struct Chime {
    notes: &'static [f32],
    at: u32,
    second: Option<f32>,
}

/// Notaların arası ve son notanın sönmesi, sn
const STEP: f32 = 0.22;
const TAIL: f32 = 2.2;

impl Chime {
    pub fn new(t: Tune) -> Self {
        const UP: [f32; 3] = [523.25, 659.26, 783.99];
        const DOWN: [f32; 3] = [783.99, 659.26, 523.25];
        const ALL: [f32; 4] = [523.25, 659.26, 783.99, 1046.5];
        Self {
            notes: match t {
                Tune::Rest => &DOWN,
                Tune::Work => &UP,
                Tune::Done => &ALL,
            },
            at: 0,
            second: None,
        }
    }

    fn length(&self) -> f32 {
        STEP * (self.notes.len() - 1) as f32 + TAIL
    }
}

impl Iterator for Chime {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(v) = self.second.take() {
            return Some(v);
        }
        let t = self.at as f32 / RATE as f32;
        if t >= self.length() {
            return None;
        }
        self.at += 1;
        let mut v = 0.0;
        for (i, hz) in self.notes.iter().enumerate() {
            let s = t - i as f32 * STEP;
            if s < 0.0 {
                break;
            }
            // çanın kısmi sesleri; baştaki 4 ms'lik yükselme "çıt"ı önler
            let tone = |k: f32, life: f32| (TAU * hz * k * s).sin() * (-s / life).exp();
            let rise = (s / 0.004).min(1.0);
            v += 0.15 * rise * (tone(1.0, 0.62) + 0.3 * tone(2.76, 0.3) + 0.1 * tone(5.4, 0.12));
        }
        // sonda tamamen sussun
        let v = v * ((self.length() - t) / 0.3).min(1.0);
        self.second = Some(v);
        Some(v)
    }
}

impl Source for Chime {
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
        Some(Duration::from_secs_f32(self.length()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::iso_to_unix;

    fn at(s: &str) -> i64 {
        iso_to_unix(s).unwrap()
    }

    #[test]
    fn chimes_are_short_soft_and_end_in_silence() {
        for t in [Tune::Rest, Tune::Work, Tune::Done] {
            let v: Vec<f32> = Chime::new(t).collect();
            let secs = v.len() as f32 / 2.0 / RATE as f32;
            assert!((2.5..3.0).contains(&secs), "{secs}");
            let peak = v.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!((0.1..0.6).contains(&peak), "{peak}");
            assert!(v[0].abs() < 1e-3 && v[v.len() - 1].abs() < 1e-3);
            assert!(v.windows(3).all(|w| (w[2] - w[0]).abs() < 0.12), "çıt var");
            assert!(v.chunks(2).all(|f| f[0] == f[1]));
        }
    }

    #[test]
    fn next_ring_follows_the_chosen_days() {
        // 2026-12-31 perşembe
        let mut a = Alarm {
            on: true,
            at: 7 * 60 + 30,
            ..Alarm::default()
        };
        assert_eq!(a.after(at("2026-12-31T05:00:00Z")), at("2026-12-31T07:30:00Z"));
        assert_eq!(a.after(at("2026-12-31T07:30:00Z")), at("2027-01-01T07:30:00Z"));
        a.days = 0b001_1111; // hafta içi
        assert_eq!(a.after(at("2026-12-31T09:00:00Z")), at("2027-01-01T07:30:00Z"));
        assert_eq!(
            a.after(at("2027-01-01T09:00:00Z")),
            at("2027-01-04T07:30:00Z"),
            "cumadan pazartesiye"
        );
        a.days = 0b100_0000; // yalnızca pazar
        assert_eq!(a.after(at("2027-01-03T07:29:59Z")), at("2027-01-03T07:30:00Z"));
        assert_eq!(a.after(at("2027-01-03T07:30:00Z")), at("2027-01-10T07:30:00Z"));
    }

    #[test]
    fn rings_late_but_not_hours_later() {
        let t = at("2027-01-01T07:30:00Z");
        assert_eq!(due(t, t - 1), Due::No);
        assert_eq!(due(t, t), Due::Ring);
        assert_eq!(due(t, t + 20 * 60), Due::Ring, "uykudan yeni uyandı");
        assert_eq!(due(t, t + 3 * 3600), Due::Missed);
    }

    #[test]
    fn one_time_alarm_turns_itself_off() {
        let now = at("2026-12-31T23:00:00Z");
        let mut a = Alarm {
            on: true,
            ..Alarm::default()
        };
        a.plan(now);
        assert_eq!(a.next, at("2027-01-01T07:30:00Z"));
        let mut b = a.clone();
        a.done(a.next);
        assert_eq!((a.on, a.next), (false, 0));
        b.days = 0x7f;
        b.done(b.next);
        assert_eq!((b.on, b.next), (true, at("2027-01-02T07:30:00Z")));
    }

    #[test]
    fn volume_rises_from_a_whisper() {
        assert_eq!(ramp(0.0, 300.0), 0.12);
        assert_eq!(ramp(300.0, 300.0), 1.0);
        assert_eq!(ramp(5.0, 0.0), 1.0);
        let v: Vec<f32> = (0..=30).map(|k| ramp(k as f32 * 10.0, 300.0)).collect();
        assert!(v.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn bells_are_audible_and_stop() {
        let on = Arc::new(AtomicBool::new(true));
        let mut b = Bells::new(on.clone());
        let v: Vec<f32> = (0..RATE as usize * 8).map(|_| b.next().unwrap()).collect();
        let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let rms = (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        assert!((0.1..0.95).contains(&peak), "{peak}");
        assert!(rms > 0.02, "{rms}");
        on.store(false, Relaxed);
        assert!(b.next().is_none());
    }

    #[test]
    fn broken_settings_are_harmless() {
        let mut a: Alarm = serde_json::from_str(r#"{"on":true,"at":9999,"days":255,"volume":0.0}"#).unwrap();
        a.sanitize();
        assert_eq!((a.on, a.at, a.days, a.volume), (false, 1439, 127, 0.1));
        let s = serde_json::to_string(&Alarm {
            source: Wake::List(4),
            ..Alarm::default()
        })
        .unwrap();
        assert_eq!(serde_json::from_str::<Alarm>(&s).unwrap().source, Wake::List(4));
    }

    #[test]
    fn time_left() {
        crate::i18n::apply(crate::i18n::LangPref::Turkish);
        assert_eq!(left_text(7 * 3600 + 12 * 60), "7 saat 12 dk");
        assert_eq!(left_text(30), "1 dk");
        assert_eq!(left_text(2 * 3600), "2 saat");
        assert_eq!(left_text(26 * 3600), "1 gün 2 saat");
    }
}
