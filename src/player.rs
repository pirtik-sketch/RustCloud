//! Rust, player.rs, rodio 0.20 ses thread'i — OutputStream !Send olduğu için kendi thread'inde yaşar.
//! Sıradaki parça önceden verilebilir (queue_next): geçiş süresi 0 ise aynı sink'e eklenip boşluksuz,
//! değilse ikinci sink'le eşit güçte geçiş (crossfade) yapılır. Konum, hızdan bağımsız SymSource sayacından okunur.
//! Ayrıca: A-B tekrar, sondaki sessizliği atlama, seviye eşitleme ve çıkış cihazı değişince kaldığı yerden sürdürme.

use crate::audio::{Fx, PosHandle, SymSource};
use crate::eq::{EqShared, EqSource};
use crate::viz::{Tap, TapSource};
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{cpal, OutputStream, OutputStreamHandle, Sink};
use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

const TICK: Duration = Duration::from_millis(100);
const FAST_TICK: Duration = Duration::from_millis(25);
/// Sistem varsayılanı izlenirken cihaz adının denetlenme aralığı
const DEVICE_POLL: Duration = Duration::from_secs(3);
/// Parça sonunda bu kadar aralıksız sessizlik varsa sıradakine geçilir
const TAIL_SILENCE: Duration = Duration::from_millis(1300);
const TAIL_ZONE: Duration = Duration::from_secs(40);

/// Çalınmaya hazır ses. `data` paylaşımlıdır: cihaz değişince aynı parça yeniden açılabilir.
#[derive(Clone)]
pub struct Clip {
    pub id: u64,
    pub data: Arc<[u8]>,
    /// SoundCloud'un bildirdiği süre; fMP4'te çözücünün süresi güvenilmez
    pub dur: Option<Duration>,
}

impl Clip {
    pub fn new(id: u64, bytes: Vec<u8>, dur_ms: u64) -> Self {
        Self {
            id,
            data: bytes.into(),
            dur: (dur_ms > 0).then(|| Duration::from_millis(dur_ms)),
        }
    }
}

pub type Loop = Option<(Duration, Duration)>;

enum Cmd {
    Load {
        gen: u64,
        clip: Clip,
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
        clip: Clip,
        fade: Duration,
    },
    ClearQueued,
    Loop(Loop),
    SkipSilence(bool),
    Normalize(bool),
    /// çıkış cihazı adı; boş = sistem varsayılanı
    Device(String),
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
    /// A-B tekrar aralığı
    pub ab: Loop,
    /// sesin gittiği cihazın adı (çıkış henüz açılmadıysa None)
    pub device: Option<Arc<str>>,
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
                    Engine::new(thread_shared, repaint, eq, tap, thread_fx).run(rx)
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

    pub fn load(&self, gen: u64, clip: Clip) {
        let _ = self.tx.send(Cmd::Load { gen, clip });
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
    /// Şu anki konumdan ileri/geri (medya tuşları için; arayüz uyurken de çalışır)
    pub fn seek_by(&self, delta_s: f64) {
        let now = self.status().pos.as_secs_f64();
        self.seek(Duration::from_secs_f64((now + delta_s).max(0.0)));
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
    /// Tempoyu bozmadan ton, yarım ton cinsinden
    pub fn set_pitch(&self, semitones: f32) {
        self.fx.set_pitch(semitones);
    }
    pub fn set_vocal_cut(&self, amount: f32) {
        self.fx.set_vocal(amount);
    }
    pub fn set_reverb(&self, mix: f32, room: f32) {
        self.fx.set_reverb(mix, room);
    }
    pub fn set_pan8d(&self, hz: f32) {
        self.fx.set_pan8d(hz);
    }
    pub fn set_normalize(&self, on: bool) {
        self.fx.set_normalize(on);
        let _ = self.tx.send(Cmd::Normalize(on));
    }
    pub fn set_skip_silence(&self, on: bool) {
        let _ = self.tx.send(Cmd::SkipSilence(on));
    }
    pub fn set_device(&self, name: &str) {
        let _ = self.tx.send(Cmd::Device(name.to_owned()));
    }
    /// A-B tekrar; parça değişince kendiliğinden kalkar
    pub fn set_loop(&self, ab: Loop) {
        let _ = self.tx.send(Cmd::Loop(ab));
    }
    /// Sıradaki parça: şu an `after` nesli çalıyorsa sonunda (ya da son `fade` içinde) `gen` olarak başlar
    pub fn queue_next(&self, after: u64, gen: u64, clip: Clip, fade: Duration) {
        let _ = self.tx.send(Cmd::QueueNext {
            after,
            gen,
            clip,
            fade,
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

/// Bilgisayardaki ses çıkışlarının adları (ayarlar için)
pub fn output_devices() -> Vec<String> {
    let mut v: Vec<String> = cpal::default_host()
        .output_devices()
        .map(|it| it.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default();
    v.sort();
    v.dedup();
    v
}

fn default_device_name() -> Option<String> {
    cpal::default_host()
        .default_output_device()
        .and_then(|d| d.name().ok())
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

/// Açık ses çıkışı
struct Output {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    /// varsayılan izlenirken açıldığı andaki varsayılan cihazın adı
    default_name: Option<String>,
    /// gerçekten kullanılan cihaz
    name: Option<Arc<str>>,
}

/// Çalan parça: sink + konum sayacı
struct Playing {
    sink: Sink,
    pos: PosHandle,
    total: Option<Duration>,
    clip: Clip,
}

/// Hazırlanmış sıradaki parça
struct Queued {
    gen: u64,
    clip: Clip,
    /// crossfade modunda geçiş anına kadar burada bekler; boşluksuz modda sink'e eklenmiştir (None)
    source: Option<SymSource>,
    fade: Duration,
    pos: PosHandle,
    total: Option<Duration>,
}

impl Queued {
    fn appended(&self) -> bool {
        self.source.is_none()
    }
}

/// Sesi kısılarak biten eski parça
struct Fading {
    sink: Sink,
    start: Instant,
    dur: Duration,
}

struct Engine {
    shared: Arc<Mutex<Shared>>,
    repaint: Repaint,
    eq: Arc<EqShared>,
    tap: Arc<Tap>,
    fx: Arc<Fx>,
    out: Option<Output>,
    /// istenen cihaz; boş = sistem varsayılanı
    device: String,
    polled: Instant,
    cur: Option<Playing>,
    queued: Option<Queued>,
    fading: Option<Fading>,
    volume: f32,
    speed: f32,
    gen: u64,
    end_reported: bool,
    ab: Loop,
    skip_silence: bool,
    /// sondaki sessizliği bu nesilde zaten atladık (iki kez atlamamak için)
    skipped: Option<u64>,
    normalize: bool,
    /// arka planda ölçümü biten parçaların (kimlik, kazanç) sonuçları
    measured: Arc<Mutex<Vec<(u64, f32)>>>,
}

impl Engine {
    fn new(
        shared: Arc<Mutex<Shared>>,
        repaint: Repaint,
        eq: Arc<EqShared>,
        tap: Arc<Tap>,
        fx: Arc<Fx>,
    ) -> Self {
        Self {
            shared,
            repaint,
            eq,
            tap,
            fx,
            out: None,
            device: String::new(),
            polled: Instant::now(),
            cur: None,
            queued: None,
            fading: None,
            volume: 0.64,
            speed: 1.0,
            gen: 0,
            end_reported: true,
            ab: None,
            skip_silence: false,
            skipped: None,
            normalize: false,
            measured: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn report(&self, msg: String) {
        self.shared.lock().unwrap().error = Some(msg);
        (self.repaint)();
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        crate::audio::boost_thread();
        loop {
            let busy = self.fading.is_some() || self.ab.is_some();
            match rx.recv_timeout(if busy { FAST_TICK } else { TICK }) {
                Ok(cmd) => self.handle(cmd),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.apply_measured();
            self.follow_default_device();
            self.wrap_loop();
            let silent = self.tail_is_silent();
            let switched = self.switch(silent);
            self.fade_step();
            self.publish(switched);
        }
    }

    // ---------- çıkış cihazı

    fn open_output(&self) -> Result<Output, String> {
        let default_name = default_device_name();
        let mut name = default_name.as_deref().map(Arc::from);
        let opened = if self.device.is_empty() {
            OutputStream::try_default()
        } else {
            let found = cpal::default_host()
                .output_devices()
                .ok()
                .and_then(|mut it| it.find(|d| d.name().is_ok_and(|n| n == self.device)));
            match found {
                Some(d) => {
                    name = Some(Arc::from(self.device.as_str()));
                    OutputStream::try_from_device(&d)
                }
                None => OutputStream::try_default(), // seçilen cihaz takılı değil
            }
        };
        opened
            .map(|(stream, handle)| Output {
                _stream: stream,
                handle,
                default_name,
                name,
            })
            .map_err(|e| {
                tf!(
                    "ses cihazı açılamadı: {}",
                    "couldn't open the audio device: {}",
                    e
                )
            })
    }

    fn new_sink(&mut self) -> Result<Sink, String> {
        if self.out.is_none() {
            self.out = Some(self.open_output()?);
        }
        let out = self.out.as_ref().expect("az önce açıldı");
        Sink::try_new(&out.handle)
            .map_err(|e| tf!("ses çıkışı açılamadı: {}", "couldn't open audio output: {}", e))
    }

    /// Kulaklık takıldı/çıkarıldı: varsayılan cihaz değiştiyse sesi oraya taşı
    fn follow_default_device(&mut self) {
        if !self.device.is_empty() || self.polled.elapsed() < DEVICE_POLL {
            return;
        }
        self.polled = Instant::now();
        let Some(out) = &self.out else { return };
        let now = default_device_name();
        if now.is_some() && now != out.default_name {
            self.reopen();
        }
    }

    /// Çıkışı yeniden aç; çalan ve hazırlanan parçayı kaldığı yerden yeni cihaza taşı
    fn reopen(&mut self) {
        let old = self
            .cur
            .take()
            .map(|c| (c.clip.clone(), c.pos.get(), c.sink.is_paused()));
        if let Some(f) = self.fading.take() {
            f.sink.stop();
        }
        let queued = self.queued.take();
        self.out = None;
        let Some((clip, at, paused)) = old else { return };
        match self.start(clip, at) {
            Ok(()) => {
                if paused {
                    if let Some(c) = &self.cur {
                        c.sink.pause();
                    }
                }
                if let Some(q) = queued {
                    self.enqueue(q.gen, q.clip, q.fade);
                }
            }
            Err(e) => self.report(e),
        }
    }

    // ---------- kaynaklar

    fn decode(&self, clip: &Clip) -> Result<SymSource, String> {
        let gain = self.gain_of(clip);
        // symphonia bozuk/beklenmedik veride panic atabilir; yakalayıp hata göster
        match panic::catch_unwind(AssertUnwindSafe(|| {
            SymSource::new(clip.data.clone(), self.fx.clone(), gain)
        })) {
            Ok(r) => r,
            Err(p) => Err(tf!("çözücü çöktü: {}", "decoder crashed: {}", panic_text(&p))),
        }
    }

    /// Bilinen seviye kazancı; bilinmiyorsa 1 ile başlar, ölçüm arka planda yapılıp sonradan uygulanır
    fn gain_of(&self, clip: &Clip) -> f32 {
        if let Some((l, p)) = crate::loudness::cached(clip.id) {
            return crate::loudness::gain_for(l, p);
        }
        if self.normalize {
            let (out, clip) = (self.measured.clone(), clip.clone());
            let _ = thread::Builder::new().name("loudness".into()).spawn(move || {
                let r = panic::catch_unwind(AssertUnwindSafe(|| {
                    crate::audio::track_gain(clip.id, &clip.data, clip.dur.unwrap_or_default())
                }));
                if let Ok(gain) = r {
                    out.lock().unwrap().push((clip.id, gain));
                }
            });
        }
        1.0
    }

    /// Ölçümü sonradan biten parçaların kazancını uygula
    fn apply_measured(&self) {
        for (id, gain) in self.measured.lock().unwrap().drain(..) {
            if let Some(c) = self.cur.as_ref().filter(|c| c.clip.id == id) {
                c.pos.set_gain(gain);
            }
            if let Some(q) = self.queued.as_ref().filter(|q| q.clip.id == id) {
                q.pos.set_gain(gain);
            }
        }
    }

    fn chain(&self, src: SymSource) -> TapSource<EqSource<SymSource>> {
        TapSource::new(EqSource::new(src, self.eq.clone()), self.tap.clone())
    }

    fn start(&mut self, clip: Clip, at: Duration) -> Result<(), String> {
        let source = self
            .decode(&clip)
            .map_err(|e| tf!("ses çözülemedi: {}", "couldn't decode audio: {}", e))?;
        let sink = self.new_sink()?;
        sink.set_volume(self.volume);
        sink.set_speed(self.speed);
        let (pos, total) = (source.pos_handle(), pick_total(clip.dur, source.total()));
        if !at.is_zero() {
            pos.seek(at);
        }
        sink.append(self.chain(source));
        self.cur = Some(Playing {
            sink,
            pos,
            total,
            clip,
        });
        Ok(())
    }

    fn enqueue(&mut self, gen: u64, clip: Clip, fade: Duration) {
        let source = match self.decode(&clip) {
            Ok(s) => s,
            Err(e) => {
                self.report(tf!(
                    "sıradaki çözülemedi: {}",
                    "couldn't decode the next track: {}",
                    e
                ));
                return;
            }
        };
        let (pos, total) = (source.pos_handle(), pick_total(clip.dur, source.total()));
        let Some(c) = &self.cur else { return };
        let source = if fade.is_zero() || c.total.is_none() {
            // boşluksuz: aynı sink'in sırasına ekle, rodio arka arkaya çalar
            c.sink.append(self.chain(source));
            None
        } else {
            Some(source)
        };
        self.queued = Some(Queued {
            gen,
            clip,
            source,
            fade,
            pos,
            total,
        });
    }

    fn sinks(&self) -> impl Iterator<Item = &Sink> {
        self.cur
            .iter()
            .map(|c| &c.sink)
            .chain(self.fading.iter().map(|f| &f.sink))
    }

    fn stop_all(&mut self) {
        for s in self.sinks() {
            s.stop();
        }
        self.cur = None;
        self.fading = None;
        self.queued = None;
        self.ab = None;
        self.end_reported = true;
    }

    // ---------- komutlar

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Load { gen, clip } => {
                self.stop_all();
                self.gen = gen;
                self.shared.lock().unwrap().ended = None;
                match self.start(clip, Duration::ZERO) {
                    Ok(()) => self.end_reported = false,
                    Err(e) => self.report(e),
                }
            }
            Cmd::QueueNext {
                after,
                gen,
                clip,
                fade,
            } => {
                // bu arada başka parça başladıysa eski hazırlık geçersiz
                if after == self.gen && self.cur.is_some() && self.queued.is_none() {
                    self.enqueue(gen, clip, fade);
                }
            }
            Cmd::ClearQueued => {
                // sink'e eklenmiş olanı geri alamayız; o durumda bırak, parça bitince yine geçilir
                if self.queued.as_ref().is_some_and(|q| !q.appended()) {
                    self.queued = None;
                }
            }
            Cmd::Toggle => {
                if let Some(c) = &self.cur {
                    let pause = !c.sink.is_paused();
                    for s in self.sinks() {
                        if pause {
                            s.pause();
                        } else {
                            s.play();
                        }
                    }
                }
            }
            Cmd::Play => self.sinks().for_each(Sink::play),
            Cmd::Pause => self.sinks().for_each(Sink::pause),
            Cmd::Seek(to) => self.seek(to),
            Cmd::Volume(v) => {
                self.volume = v;
                if self.fading.is_none() {
                    if let Some(c) = &self.cur {
                        c.sink.set_volume(v);
                    }
                }
            }
            Cmd::Speed(v) => {
                self.speed = v.clamp(0.5, 2.0);
                for s in self.sinks() {
                    s.set_speed(self.speed);
                }
            }
            Cmd::Stop => self.stop_all(),
            Cmd::Loop(ab) => {
                self.ab = ab.filter(|(a, b)| *b > *a + Duration::from_millis(300));
            }
            Cmd::SkipSilence(on) => self.skip_silence = on,
            Cmd::Normalize(on) => {
                self.normalize = on;
                if on {
                    // çalan parça ölçülmemişse şimdi ölç
                    if let Some(c) = &self.cur {
                        c.pos.set_gain(self.gain_of(&c.clip));
                    }
                }
            }
            Cmd::Device(name) => {
                if name != self.device {
                    self.device = name;
                    self.reopen();
                }
            }
        }
    }

    fn seek(&mut self, to: Duration) {
        if let Some(f) = self.fading.take() {
            f.sink.stop();
        }
        if let Some(c) = &self.cur {
            c.sink.set_volume(self.volume);
            // rodio'nun try_seek'i hız katmanından geçerken konumu hızla çarpıyordu (1.25x'te
            // tıklanan yerin ilerisine gidiyordu); doğrudan çözücüye sarıyoruz
            // süre makul değilse sınırlama yapma (eski hata: süre ~0 görünüp hep başa sarıyordu)
            let to = match c.total {
                Some(t) if t > Duration::from_secs(5) => to.min(t.saturating_sub(Duration::from_millis(200))),
                _ => to,
            };
            c.pos.seek(to);
        }
    }

    // ---------- her turda

    fn wrap_loop(&mut self) {
        let (Some((a, b)), Some(c)) = (self.ab, &self.cur) else {
            return;
        };
        if !c.sink.is_paused() && c.pos.get() >= b {
            c.pos.seek(a);
        }
    }

    /// Parçanın sonundayız ve bir süredir ses yok
    fn tail_is_silent(&mut self) -> bool {
        let Some(c) = &self.cur else { return false };
        if !self.skip_silence
            || self.ab.is_some()
            || self.fading.is_some()
            || self.skipped == Some(self.gen)
            || c.sink.is_paused()
        {
            return false;
        }
        let pos = c.pos.get();
        let near_end = c.total.is_some_and(|t| {
            let left = t.saturating_sub(pos);
            left < TAIL_ZONE.min(t / 4) && left > Duration::from_millis(300)
        });
        if !near_end || self.tap.silence() < TAIL_SILENCE {
            return false;
        }
        self.skipped = Some(self.gen);
        true
    }

    /// Hazırlanan parçaya geçiş; geçildiyse true
    fn switch(&mut self, tail_silent: bool) -> bool {
        enum Go {
            No,
            Gapless,
            Fade(Duration),
        }
        let go = match (&self.cur, &self.queued) {
            (Some(c), Some(q)) if q.appended() => {
                if tail_silent {
                    c.sink.skip_one();
                }
                // boşluksuz: sink'te tek kaynak kaldıysa ilki bitti, ikincisi çalıyor
                if c.sink.len() <= 1 {
                    Go::Gapless
                } else {
                    Go::No
                }
            }
            (Some(c), Some(q)) if !c.sink.is_paused() => {
                let left = c.total.map(|t| t.saturating_sub(c.pos.get()));
                if tail_silent || c.sink.empty() {
                    Go::Fade(Duration::ZERO)
                } else if left.is_some_and(|r| r <= q.fade) {
                    Go::Fade(left.unwrap_or_default().min(q.fade))
                } else {
                    Go::No
                }
            }
            (Some(c), None) => {
                if tail_silent {
                    c.sink.skip_one(); // sırada hazır parça yok: bitmiş say
                }
                Go::No
            }
            _ => Go::No,
        };
        match go {
            Go::No => false,
            Go::Gapless => {
                let (Some(q), Some(c)) = (self.queued.take(), self.cur.take()) else {
                    return false;
                };
                self.cur = Some(Playing {
                    sink: c.sink,
                    pos: q.pos,
                    total: q.total,
                    clip: q.clip,
                });
                self.switched_to(q.gen);
                true
            }
            Go::Fade(fade) => {
                let sink = match self.new_sink() {
                    Ok(s) => s,
                    Err(e) => {
                        self.queued = None;
                        self.report(e);
                        return false;
                    }
                };
                let Some(mut q) = self.queued.take() else {
                    return false;
                };
                let Some(source) = q.source.take() else {
                    return false;
                };
                sink.set_volume(0.0);
                sink.set_speed(self.speed);
                sink.append(self.chain(source));
                if let Some(f) = self.fading.take() {
                    f.sink.stop();
                }
                if let Some(old) = self.cur.take() {
                    if fade.is_zero() {
                        old.sink.stop();
                    } else {
                        self.fading = Some(Fading {
                            sink: old.sink,
                            start: Instant::now(),
                            dur: fade,
                        });
                    }
                }
                if self.fading.is_none() {
                    sink.set_volume(self.volume);
                }
                self.cur = Some(Playing {
                    sink,
                    pos: q.pos,
                    total: q.total,
                    clip: q.clip,
                });
                self.switched_to(q.gen);
                true
            }
        }
    }

    fn switched_to(&mut self, gen: u64) {
        self.gen = gen;
        self.ab = None;
        self.end_reported = false;
        self.shared.lock().unwrap().ended = None;
    }

    /// Geçiş sesi: eşit güç eğrisi
    fn fade_step(&mut self) {
        let Some(f) = &self.fading else { return };
        let t = (f.start.elapsed().as_secs_f32() / f.dur.as_secs_f32().max(0.001)).clamp(0.0, 1.0);
        let a = t * std::f32::consts::FRAC_PI_2;
        f.sink.set_volume(self.volume * a.cos());
        if let Some(c) = &self.cur {
            c.sink.set_volume(self.volume * a.sin());
        }
        if t >= 1.0 || f.sink.empty() {
            f.sink.stop();
            self.fading = None;
            if let Some(c) = &self.cur {
                c.sink.set_volume(self.volume);
            }
        }
    }

    fn publish(&mut self, switched: bool) {
        let mut wake = switched;
        {
            let mut sh = self.shared.lock().unwrap();
            sh.status.gen = self.gen;
            sh.status.ab = self.ab;
            sh.status.device = self.out.as_ref().and_then(|o| o.name.clone());
            sh.status.queued = self.queued.as_ref().map(|q| q.gen);
            sh.status.queued_locked = self.queued.as_ref().is_some_and(Queued::appended);
            match &self.cur {
                Some(c) => {
                    sh.status.pos = c.pos.get();
                    sh.status.total = c.total;
                    sh.status.paused = c.sink.is_paused();
                    sh.status.active = !c.sink.empty();
                    if c.sink.empty() && !self.end_reported {
                        self.end_reported = true;
                        sh.ended = Some(self.gen);
                        wake = true;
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
        if wake {
            (self.repaint)();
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
