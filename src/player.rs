//! Rust, player.rs, rodio 0.20 ses thread'i — OutputStream !Send olduğu için kendi thread'inde yaşar.
//! Sıradaki parça önceden verilebilir (queue_next): geçiş süresi 0 ise aynı sink'e eklenip boşluksuz,
//! değilse ikinci sink'le eşit güçte geçiş (crossfade) yapılır. Konum, hızdan bağımsız SymSource sayacından okunur.

use crate::audio::{Fx, PosHandle, SymSource};
use crate::eq::{EqShared, EqSource};
use crate::viz::{Tap, TapSource};
use rodio::{OutputStream, Sink};
use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

const TICK: Duration = Duration::from_millis(100);
const FADE_TICK: Duration = Duration::from_millis(25);

enum Cmd {
    Load {
        gen: u64,
        bytes: Vec<u8>,
        /// SoundCloud'un bildirdiği süre; fMP4'te çözücünün süresi güvenilmez
        dur: Option<Duration>,
    },
    Toggle,
    Play,
    Pause,
    Seek(Duration),
    Volume(f32),
    Speed(f32),
    Stop,
    /// `after` nesli çalarken sıradaki parçayı hazırla
    QueueNext {
        after: u64,
        gen: u64,
        bytes: Vec<u8>,
        fade: Duration,
        dur: Option<Duration>,
    },
    ClearQueued,
}

#[derive(Clone, Default)]
pub struct Status {
    /// Şu an sink'te olan parçanın nesli (UI'daki gen ile eşleşmeli)
    pub gen: u64,
    pub pos: Duration,
    pub paused: bool,
    pub active: bool,
    /// çalan parçanın çözücüden gelen süresi (bilinmiyorsa None)
    pub total: Option<Duration>,
    /// sıraya hazırlanmış parçanın nesli
    pub queued: Option<u64>,
    /// hazırlanan parça sink'e eklendi (boşluksuz), artık geri alınamaz
    pub queued_locked: bool,
}

#[derive(Default)]
struct Shared {
    status: Status,
    ended: Option<u64>,
    error: Option<String>,
}

/// Klonlanabilir: arayüz, devam ettirici ve medya tuşları aynı ses thread'ini kullanır.
#[derive(Clone)]
pub struct Player {
    tx: Sender<Cmd>,
    shared: Arc<Mutex<Shared>>,
    fx: Arc<Fx>,
}

impl Player {
    pub fn new(repaint: Repaint, eq: Arc<EqShared>, tap: Arc<Tap>) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let thread_shared = shared.clone();
        let fx = Fx::new();
        let thread_fx = fx.clone();
        thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let crash_shared = thread_shared.clone();
                let crash_repaint = repaint.clone();
                if let Err(p) = panic::catch_unwind(AssertUnwindSafe(|| {
                    run(rx, thread_shared, repaint, eq, tap, thread_fx)
                })) {
                    if let Ok(mut sh) = crash_shared.lock() {
                        sh.error = Some(tf!(
                            "ses sistemi çöktü: {}",
                            "audio system crashed: {}",
                            panic_text(&p)
                        ));
                    }
                    crash_repaint();
                }
            })
            .expect("audio thread başlatılamadı");
        Self { tx, shared, fx }
    }

    /// `dur`: parçanın gerçek süresi (bilinmiyorsa None)
    pub fn load(&self, gen: u64, bytes: Vec<u8>, dur: Option<Duration>) {
        let _ = self.tx.send(Cmd::Load { gen, bytes, dur });
    }
    pub fn toggle(&self) {
        let _ = self.tx.send(Cmd::Toggle);
    }
    pub fn play(&self) {
        let _ = self.tx.send(Cmd::Play);
    }
    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }
    pub fn seek(&self, to: Duration) {
        let _ = self.tx.send(Cmd::Seek(to));
    }
    pub fn set_volume(&self, v: f32) {
        let _ = self.tx.send(Cmd::Volume(v));
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
    /// `keep_pitch`: yalnızca tempo değişir (ton aynı); değilse plak gibi ton da değişir (nightcore)
    pub fn set_speed(&self, v: f32, keep_pitch: bool) {
        if keep_pitch {
            self.fx.set_tempo(v);
            let _ = self.tx.send(Cmd::Speed(1.0));
        } else {
            self.fx.set_tempo(1.0);
            let _ = self.tx.send(Cmd::Speed(v));
        }
    }
    pub fn set_reverb(&self, mix: f32, room: f32) {
        self.fx.set_reverb(mix, room);
    }
    pub fn set_pan8d(&self, hz: f32) {
        self.fx.set_pan8d(hz);
    }
    /// Sıradaki parça: şu an `after` nesli çalıyorsa sonunda (ya da son `fade` içinde) `gen` olarak başlar
    pub fn queue_next(&self, after: u64, gen: u64, bytes: Vec<u8>, fade: Duration, dur: Option<Duration>) {
        let _ = self.tx.send(Cmd::QueueNext {
            after,
            gen,
            bytes,
            fade,
            dur,
        });
    }
    pub fn clear_queued(&self) {
        let _ = self.tx.send(Cmd::ClearQueued);
    }

    pub fn status(&self) -> Status {
        self.shared.lock().unwrap().status.clone()
    }
    /// Bitti bilgisini silmeden okur (arayüz uyurken devam ettirici için).
    pub fn peek_ended(&self) -> Option<u64> {
        self.shared.lock().unwrap().ended
    }
    pub fn take_ended(&self) -> Option<u64> {
        self.shared.lock().unwrap().ended.take()
    }
    pub fn take_error(&self) -> Option<String> {
        self.shared.lock().unwrap().error.take()
    }
}

pub fn panic_text(p: &Box<dyn Any + Send>) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "bilinmeyen panic".to_owned()
    }
}

/// Çalan parça: sink + konum sayacı
struct Playing {
    sink: Sink,
    pos: PosHandle,
    total: Option<Duration>,
}

/// Hazırlanmış sıradaki parça
struct Queued {
    gen: u64,
    /// crossfade modunda geçiş anına kadar burada bekler; boşluksuz modda sink'e eklenmiştir (None)
    source: Option<SymSource>,
    fade: Duration,
    /// boşluksuz modda kaynak zaten aynı sink'e eklendi; konum sayacı burada bekler
    appended: Option<(PosHandle, Option<Duration>)>,
    total: Option<Duration>,
}

/// Sesi kısılarak biten eski parça
struct Fading {
    sink: Sink,
    start: Instant,
    dur: Duration,
}

fn run(
    rx: Receiver<Cmd>,
    shared: Arc<Mutex<Shared>>,
    repaint: Repaint,
    eq: Arc<EqShared>,
    tap: Arc<Tap>,
    fx: Arc<Fx>,
) {
    crate::audio::boost_thread();
    let report = |msg: String| {
        shared.lock().unwrap().error = Some(msg);
        repaint();
    };

    let (_stream, handle) = match OutputStream::try_default() {
        Ok(v) => v,
        Err(e) => {
            report(tf!(
                "ses cihazı açılamadı: {}",
                "couldn't open the audio device: {}",
                e
            ));
            while rx.recv().is_ok() {}
            return;
        }
    };

    let decode = |bytes: Vec<u8>| -> Result<SymSource, String> {
        // symphonia bozuk/beklenmedik veride panic atabilir; yakalayıp hata göster
        match panic::catch_unwind(AssertUnwindSafe(|| SymSource::new(bytes, fx.clone()))) {
            Ok(r) => r,
            Err(p) => Err(tf!("çözücü çöktü: {}", "decoder crashed: {}", panic_text(&p))),
        }
    };
    let chain = |src: SymSource| TapSource::new(EqSource::new(src, eq.clone()), tap.clone());

    let mut cur: Option<Playing> = None;
    let mut queued: Option<Queued> = None;
    let mut fading: Option<Fading> = None;
    let mut volume = 0.64_f32;
    let mut speed = 1.0_f32;
    let mut gen = 0_u64;
    let mut end_reported = true;

    loop {
        let tick = if fading.is_some() { FADE_TICK } else { TICK };
        match rx.recv_timeout(tick) {
            Ok(Cmd::Load { gen: g, bytes, dur }) => {
                if let Some(old) = cur.take() {
                    old.sink.stop();
                }
                if let Some(f) = fading.take() {
                    f.sink.stop();
                }
                queued = None;
                gen = g;
                end_reported = true;
                shared.lock().unwrap().ended = None;
                match decode(bytes) {
                    Ok(source) => match Sink::try_new(&handle) {
                        Ok(s) => {
                            s.set_volume(volume);
                            s.set_speed(speed);
                            let (pos, total) = (source.pos_handle(), pick_total(dur, source.total()));
                            s.append(chain(source));
                            cur = Some(Playing { sink: s, pos, total });
                            end_reported = false;
                        }
                        Err(e) => report(tf!(
                            "ses çıkışı açılamadı: {}",
                            "couldn't open audio output: {}",
                            e
                        )),
                    },
                    Err(e) => report(tf!("ses çözülemedi: {}", "couldn't decode audio: {}", e)),
                }
            }
            Ok(Cmd::QueueNext {
                after,
                gen: g,
                bytes,
                fade,
                dur,
            }) => {
                // bu arada başka parça başladıysa eski hazırlık geçersiz
                if after == gen && cur.is_some() && queued.is_none() {
                    match decode(bytes) {
                        Ok(source) => {
                            let total_known = cur.as_ref().is_some_and(|c| c.total.is_some());
                            let q = if fade.is_zero() || !total_known {
                                // boşluksuz: aynı sink'in sırasına ekle, rodio arka arkaya çalar
                                let handle = (source.pos_handle(), pick_total(dur, source.total()));
                                if let Some(c) = &cur {
                                    c.sink.append(chain(source));
                                }
                                Queued {
                                    gen: g,
                                    source: None,
                                    fade,
                                    appended: Some(handle),
                                    total: dur,
                                }
                            } else {
                                Queued {
                                    gen: g,
                                    total: pick_total(dur, source.total()),
                                    source: Some(source),
                                    fade,
                                    appended: None,
                                }
                            };
                            queued = Some(q);
                        }
                        Err(e) => report(tf!(
                            "sıradaki çözülemedi: {}",
                            "couldn't decode the next track: {}",
                            e
                        )),
                    }
                }
            }
            Ok(Cmd::ClearQueued) => {
                // sink'e eklenmiş olanı geri alamayız; o durumda bırak, parça bitince yine geçilir
                if queued.as_ref().is_some_and(|q| q.appended.is_none()) {
                    queued = None;
                }
            }
            Ok(Cmd::Toggle) => {
                if let Some(c) = &cur {
                    let pause = !c.sink.is_paused();
                    for s in std::iter::once(&c.sink).chain(fading.as_ref().map(|f| &f.sink)) {
                        if pause {
                            s.pause();
                        } else {
                            s.play();
                        }
                    }
                }
            }
            Ok(Cmd::Play) => {
                if let Some(c) = &cur {
                    c.sink.play();
                }
                if let Some(f) = &fading {
                    f.sink.play();
                }
            }
            Ok(Cmd::Pause) => {
                if let Some(c) = &cur {
                    c.sink.pause();
                }
                if let Some(f) = &fading {
                    f.sink.pause();
                }
            }
            Ok(Cmd::Seek(to)) => {
                if let Some(f) = fading.take() {
                    f.sink.stop();
                }
                if let Some(c) = &cur {
                    c.sink.set_volume(volume);
                    // rodio'nun try_seek'i hız katmanından geçerken konumu hızla çarpıyordu (1.25x'te
                    // tıklanan yerin ilerisine gidiyordu); doğrudan çözücüye sarıyoruz
                    // süre makul değilse sınırlama yapma (eski hata: süre ~0 görünüp hep başa sarıyordu)
                    let to = match c.total {
                        Some(t) if t > Duration::from_secs(5) => {
                            to.min(t.saturating_sub(Duration::from_millis(200)))
                        }
                        _ => to,
                    };
                    c.pos.seek(to);
                }
            }
            Ok(Cmd::Volume(v)) => {
                volume = v;
                if fading.is_none() {
                    if let Some(c) = &cur {
                        c.sink.set_volume(v);
                    }
                }
            }
            Ok(Cmd::Speed(v)) => {
                speed = v.clamp(0.5, 2.0);
                for s in cur.iter().map(|c| &c.sink).chain(fading.iter().map(|f| &f.sink)) {
                    s.set_speed(speed);
                }
            }
            Ok(Cmd::Stop) => {
                if let Some(c) = cur.take() {
                    c.sink.stop();
                }
                if let Some(f) = fading.take() {
                    f.sink.stop();
                }
                queued = None;
                end_reported = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        // --- sıradakine geçiş ---
        enum Switch {
            None,
            Gapless,
            Fade(Option<Duration>),
        }
        let decision = match (&cur, &queued) {
            (Some(c), Some(q)) if q.appended.is_some() => {
                // boşluksuz: sink'te tek kaynak kaldıysa ilki bitti, ikincisi çalıyor
                if c.sink.len() <= 1 {
                    Switch::Gapless
                } else {
                    Switch::None
                }
            }
            (Some(c), Some(q)) if !c.sink.is_paused() => {
                let remaining = c.total.map(|t| t.saturating_sub(c.pos.get()));
                if remaining.is_some_and(|r| r <= q.fade) || c.sink.empty() {
                    Switch::Fade(remaining)
                } else {
                    Switch::None
                }
            }
            _ => Switch::None,
        };
        let mut switched = false;
        match decision {
            Switch::None => {}
            Switch::Gapless => {
                let q = queued.take().expect("hazır parça vardı");
                let (pos, total) = q.appended.expect("boşluksuz modda dolu");
                let sink = take_sink(&mut cur);
                cur = Some(Playing { sink, pos, total });
                gen = q.gen;
                switched = true;
            }
            Switch::Fade(remaining) => {
                let mut q = queued.take().expect("hazır parça vardı");
                if let (Some(source), Ok(s)) = (q.source.take(), Sink::try_new(&handle)) {
                    s.set_volume(0.0);
                    s.set_speed(speed);
                    let (pos, total) = (source.pos_handle(), q.total);
                    s.append(chain(source));
                    let old = take_sink(&mut cur);
                    if let Some(f) = fading.take() {
                        f.sink.stop();
                    }
                    let fade = remaining.unwrap_or(Duration::ZERO).min(q.fade);
                    if fade.is_zero() {
                        old.stop();
                        s.set_volume(volume);
                    } else {
                        fading = Some(Fading {
                            sink: old,
                            start: Instant::now(),
                            dur: fade,
                        });
                    }
                    cur = Some(Playing { sink: s, pos, total });
                    gen = q.gen;
                    switched = true;
                }
            }
        }
        if switched {
            end_reported = false;
            shared.lock().unwrap().ended = None;
        }

        // --- geçiş sesi: eşit güç eğrisi ---
        if let Some(f) = &fading {
            let t = (f.start.elapsed().as_secs_f32() / f.dur.as_secs_f32().max(0.001)).clamp(0.0, 1.0);
            let a = t * std::f32::consts::FRAC_PI_2;
            f.sink.set_volume(volume * a.cos());
            if let Some(c) = &cur {
                c.sink.set_volume(volume * a.sin());
            }
            if t >= 1.0 || f.sink.empty() {
                f.sink.stop();
                fading = None;
                if let Some(c) = &cur {
                    c.sink.set_volume(volume);
                }
            }
        }

        let mut ended_now = switched;
        {
            let mut sh = shared.lock().unwrap();
            sh.status.gen = gen;
            sh.status.queued = queued.as_ref().map(|q| q.gen);
            sh.status.queued_locked = queued.as_ref().is_some_and(|q| q.appended.is_some());
            match &cur {
                Some(c) => {
                    sh.status.pos = c.pos.get();
                    sh.status.total = c.total;
                    sh.status.paused = c.sink.is_paused();
                    sh.status.active = !c.sink.empty();
                    if c.sink.empty() && !end_reported {
                        end_reported = true;
                        sh.ended = Some(gen);
                        ended_now = true;
                    }
                }
                None => {
                    sh.status.pos = Duration::ZERO;
                    sh.status.total = None;
                    sh.status.active = false;
                    sh.status.paused = false;
                }
            }
        }
        if ended_now {
            repaint();
        }
    }
}

/// SoundCloud süresi varsa onu kullan: fragmented MP4'te çözücünün bildirdiği süre güvenilmez
/// (çoğu zaman yalnızca ilk parçanınki) ve sarmayı/geçişi bozar
fn pick_total(hint: Option<Duration>, decoder: Option<Duration>) -> Option<Duration> {
    match (hint, decoder) {
        (Some(h), _) if h > Duration::from_secs(1) => Some(h),
        (_, Some(d)) if d > Duration::from_secs(5) => Some(d),
        _ => None,
    }
}

fn take_sink(cur: &mut Option<Playing>) -> Sink {
    cur.take().expect("çalan parça vardı").sink
}
