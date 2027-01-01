//! Rust, player.rs, rodio 0.20 ses thread'i — OutputStream !Send olduğu için kendi thread'inde yaşar.
//! Sıradaki parça önceden verilebilir (queue_next): geçiş süresi 0 ise aynı sink'e eklenip boşluksuz,
//! değilse ikinci sink'le eşit güçte geçiş (crossfade) yapılır. Konum, hızdan bağımsız SymSource sayacından okunur.
//! Otomatik DJ'de geçiş arka planda planlanır (dj.rs); yeni parçanın sink'i önceden kurulur, sessiz bekler ve eski
//! parça plandaki vuruşa gelince örneği örneğine birlikte başlar (CueSource). Hacim ve bas eğrileri kaynağın içindedir.
//! Ayrıca: A-B tekrar, sondaki sessizliği atlama, seviye eşitleme, çıkış cihazı değişince kaldığı yerden sürdürme,
//! şarkıya özel ses (sounds.rs), duraklatırken ve atlarken yumuşak susma (gate.rs), müziği bekletip başka bir parçanın
//! kısa bir bölümünü çalma (önizleme), plağı elle çevirme (scratch.rs) ve kendi sink'inde müziğin altından giden ortam sesleri (ambience.rs).

use crate::alarm::{Bells, Chime, Tune};
use crate::ambience::{AirSource, Levels};
use crate::audio::{Cue, CueSource, Fx, PosHandle, SymSource};
use crate::dj::{self, Mix};
use crate::eq::{EqShared, EqSource};
use crate::gate::{self, Gate, GateSource};
use crate::scratch::{Scratch, ScratchSource};
use crate::sounds::Live;
use crate::viz::{Tap, TapSource};
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{cpal, OutputStream, OutputStreamHandle, Sink};
use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

const TICK: Duration = Duration::from_millis(100);
const FAST_TICK: Duration = Duration::from_millis(25);
/// Sistem varsayılanı izlenirken cihaz adının denetlenme aralığı
const DEVICE_POLL: Duration = Duration::from_secs(3);
const AIR_RETRY: Duration = Duration::from_secs(5);
/// Parça bitince ortam sesleri bu kadar daha sürer (sıradaki o arada başlar)
const AIR_LINGER: Duration = Duration::from_secs(10);
/// Parça sonunda bu kadar aralıksız sessizlik varsa sıradakine geçilir
const TAIL_SILENCE: Duration = Duration::from_millis(1300);
const TAIL_ZONE: Duration = Duration::from_secs(40);
/// Otomatik DJ: yeni parçanın sink'i geçişten bu kadar önce kurulur (sn)
const ARM: f64 = 2.0;
/// Ses yumuşakça kısılırken en çok bu kadar beklenir (ses kartı örnek çekmiyorsa)
const HUSH_MAX: Duration = Duration::from_millis(600);
/// Otomatik DJ açıkken vuruşu eşlenemeyen parçalarda geçiş, ayarda süre seçilmemişse
const PLAIN_FADE: Duration = Duration::from_secs(5);

/// Çalınmaya hazır ses. `data` paylaşımlıdır: cihaz değişince aynı parça yeniden açılabilir.
#[derive(Clone)]
pub struct Clip {
    pub id: u64,
    pub data: Arc<[u8]>,
    /// SoundCloud'un bildirdiği süre; fMP4'te çözücünün süresi güvenilmez
    pub dur: Option<Duration>,
    /// şarkıya özel ses
    pub own: Option<Arc<Live>>,
}

impl Clip {
    pub fn new(id: u64, bytes: Vec<u8>, dur_ms: u64) -> Self {
        Self {
            id,
            data: bytes.into(),
            dur: (dur_ms > 0).then(|| Duration::from_millis(dur_ms)),
            own: crate::sounds::live(id),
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
        /// otomatik DJ
        auto: bool,
    },
    ClearQueued,
    Loop(Loop),
    SkipSilence(bool),
    Normalize(bool),
    /// çıkış cihazı adı; boş = sistem varsayılanı
    Device(String),
    /// çalan çıkış ortadan kalkınca duraklat
    PauseUnplugged(bool),
    /// çalar saatin çanları (müzik çalınamıyorsa)
    Bells(bool),
    /// odak turu ya da mola bitti
    Chime(Tune),
    /// bu parça çalıyorsa ya da sıradaysa sesi değişti (kendi sesi oldu ya da kalktı)
    Own {
        id: u64,
        own: Option<Arc<Live>>,
    },
    /// müziği beklet, bu parçanın `at` saniyesinden `len` saniye çal
    Peek {
        clip: Clip,
        at: f64,
        len: f64,
        gain: f32,
    },
    PeekStop,
    /// plak tutuldu: müzik susar, ses elin hareketinden gelir
    Grab(Arc<Scratch>),
    /// plak bırakıldı: müzik buradan sürer
    Release(Duration),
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
    /// otomatik DJ'nin sıradaki parça için planı
    pub mix: Option<Mix>,
    /// otomatik DJ geçişi şu an sürüyor
    pub mixing: bool,
    /// önizlemesi çalan parça ve kaçıncı saniyesinde olduğu
    pub peek: Option<(u64, f64)>,
}

#[derive(Default)]
struct Shared {
    status: Status,
    ended: Option<u64>,
    error: Option<String>,
    /// kulaklık çıktığı için duraklatıldı; arayüz haber verince sıfırlar
    unplugged: bool,
}

/// Klonlanabilir: arayüz, devam ettirici ve medya tuşları aynı ses thread'ini kullanır.
#[derive(Clone)]
pub struct Player {
    tx: Sender<Cmd>,
    shared: Arc<Mutex<Shared>>,
    fx: Arc<Fx>,
    air: Arc<Levels>,
}

impl Player {
    pub fn new(repaint: Repaint, eq: Arc<EqShared>, tap: Arc<Tap>) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let thread_shared = shared.clone();
        let fx = Fx::new();
        let thread_fx = fx.clone();
        let air = Arc::new(Levels::default());
        let thread_air = air.clone();
        thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let crash_shared = thread_shared.clone();
                let crash_repaint = repaint.clone();
                if let Err(p) = panic::catch_unwind(AssertUnwindSafe(|| {
                    Engine::new(thread_shared, repaint, eq, tap, thread_fx, thread_air).run(rx)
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
        Self { tx, shared, fx, air }
    }

    /// Müziğin altındaki ortam seslerinin düzeyleri
    pub fn air(&self) -> &Levels {
        &self.air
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
    /// Müziğin üstüne kısa bir çan
    pub fn chime(&self, t: Tune) {
        let _ = self.tx.send(Cmd::Chime(t));
    }

    pub fn set_bells(&self, on: bool) {
        let _ = self.tx.send(Cmd::Bells(on));
    }
    /// Çalan parça kendi sesine kavuştu ya da olağan sese döndü: kaldığı yerden yeni sesiyle sürer
    pub fn set_own(&self, id: u64, own: Option<Arc<Live>>) {
        let _ = self.tx.send(Cmd::Own { id, own });
    }
    /// Müzik beklerken başka bir parçanın bir bölümünü çal; bitince ya da `peek_stop`ta müzik sürer
    pub fn peek(&self, clip: Clip, at: f64, len: f64, gain: f32) {
        let _ = self.tx.send(Cmd::Peek { clip, at, len, gain });
    }
    pub fn peek_stop(&self) {
        let _ = self.tx.send(Cmd::PeekStop);
    }
    /// Çalan plağı tut; dönen değere elin yeri yazılır (bkz. `release`)
    pub fn grab(&self) -> Arc<Scratch> {
        let s = Scratch::new(self.status().pos.as_secs_f64());
        let _ = self.tx.send(Cmd::Grab(s.clone()));
        s
    }
    pub fn release(&self, at: Duration) {
        let _ = self.tx.send(Cmd::Release(at));
    }
    /// Sesi sıradaki çıkışa geçir → yeni çıkışın adı (boş: sistem varsayılanı); geçecek yer yoksa None.
    /// `pick`: aralarında gezilecekler, takılı olan ikisi yoksa hepsinde gezilir
    pub fn next_output(&self, pick: &[String]) -> Option<String> {
        let now = self.status().device;
        let next = after(&output_devices(), pick, now.as_deref())?;
        // varsayılana denk geliyorsa sistemi izlemeyi sürdür
        let name = match default_device_name() {
            Some(d) if d == next => String::new(),
            _ => next,
        };
        self.set_device(&name);
        Some(name)
    }
    /// Yeni parçaların kendi sesi bundan türetilir
    pub fn fx(&self) -> Arc<Fx> {
        self.fx.clone()
    }
    pub fn set_pause_unplugged(&self, on: bool) {
        let _ = self.tx.send(Cmd::PauseUnplugged(on));
    }
    /// Kulaklık çıktığı için duraklatıldıysa bir kez true
    pub fn take_unplugged(&self) -> bool {
        std::mem::take(&mut self.shared.lock().unwrap().unplugged)
    }
    /// A-B tekrar; parça değişince kendiliğinden kalkar
    pub fn set_loop(&self, ab: Loop) {
        let _ = self.tx.send(Cmd::Loop(ab));
    }
    /// Sıradaki parça: şu an `after` nesli çalıyorsa sonunda (ya da son `fade` içinde) `gen` olarak başlar
    /// `auto`: geçişi otomatik DJ planlasın
    pub fn queue_next(&self, after: u64, gen: u64, clip: Clip, fade: Duration, auto: bool) {
        let _ = self.tx.send(Cmd::QueueNext {
            after,
            gen,
            clip,
            fade,
            auto,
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

/// Bu adla bir ses cihazı var mı; biçimleri sorulmadığı için sık sık bakılabilir
fn device_named(name: &str) -> bool {
    cpal::default_host()
        .devices()
        .map_or(true, |mut it| it.any(|d| d.name().is_ok_and(|n| n == name)))
}

/// Çıkış cihazı takılı mı; liste alınamıyorsa takılı sayılır (yok yere duraklatılmasın)
fn device_exists(name: &str) -> bool {
    cpal::default_host()
        .output_devices()
        .map_or(true, |mut it| it.any(|d| d.name().is_ok_and(|n| n == name)))
}

/// Sıradaki çıkışın adı
fn after(all: &[String], pick: &[String], now: Option<&str>) -> Option<String> {
    let mut list: Vec<&String> = all.iter().filter(|d| pick.contains(d)).collect();
    if list.len() < 2 {
        list = all.iter().collect();
    }
    let at = list.iter().position(|d| Some(d.as_str()) == now);
    let next = list.get(at.map_or(0, |i| (i + 1) % list.len()))?;
    (Some(next.as_str()) != now).then(|| (*next).clone())
}

pub fn default_device_name() -> Option<String> {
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
    gate: Arc<Gate>,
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
    /// otomatik DJ istendi (plan arka planda hazırlanıyor ya da hazır)
    auto: bool,
    plan: Option<Mix>,
    armed: Option<Armed>,
}

impl Queued {
    fn appended(&self) -> bool {
        self.source.is_none()
    }
}

/// Otomatik DJ: kurulmuş, eski parçanın plandaki yere gelmesini sessizce bekleyen sıradaki parça
struct Armed {
    sink: Sink,
    gate: Arc<Gate>,
    cue: Cue,
    pos: PosHandle,
    mix: Mix,
}

/// Sesi kısılarak biten eski parça
struct Fading {
    sink: Sink,
    gate: Arc<Gate>,
    /// hızı kendi sesinden geliyor
    own: bool,
    start: Instant,
    dur: Duration,
    /// otomatik DJ: hacim eğrisi kaynağın içinde; parça buraya gelince bırakılır
    until: Option<(PosHandle, f64)>,
}

/// Müzik beklerken çalan kısa bölüm
struct Peek {
    id: u64,
    sink: Sink,
    gate: Arc<Gate>,
    pos: PosHandle,
    /// parçanın bu saniyesinde biter
    end: f64,
    /// kapanıyor
    leaving: bool,
    /// bitince müzik kaldığı yerden sürsün
    resume: bool,
}

/// Elle tutulan plak
struct Hand {
    scratch: Arc<Scratch>,
    sink: Sink,
    gate: Arc<Gate>,
    /// bırakınca müzik sürsün
    resume: bool,
}

/// Arka planda biten plan: (çalan nesil, sıradaki nesil, geçiş)
type Planned = Arc<Mutex<Vec<(u64, u64, Option<Mix>)>>>;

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
    pause_unplugged: bool,
    air: Arc<Levels>,
    air_sink: Option<Sink>,
    /// çıkış açılamadıysa her turda yeniden denenmesin
    air_retry: Option<Instant>,
    /// müzik en son ne zaman duyuldu
    air_heard: Option<Instant>,
    bells: Option<Sink>,
    chime: Option<Sink>,
    ringing: Arc<AtomicBool>,
    cur: Option<Playing>,
    queued: Option<Queued>,
    fading: Option<Fading>,
    /// yumuşakça susup bırakılacaklar
    leaving: Vec<(Sink, Arc<Gate>, Instant)>,
    /// duraklatıldı, ses birazdan tamamen susacak
    hushing: Option<Instant>,
    peek: Option<Peek>,
    hand: Option<Hand>,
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
    planned: Planned,
}

impl Engine {
    fn new(
        shared: Arc<Mutex<Shared>>,
        repaint: Repaint,
        eq: Arc<EqShared>,
        tap: Arc<Tap>,
        fx: Arc<Fx>,
        air: Arc<Levels>,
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
            pause_unplugged: true,
            air,
            air_sink: None,
            air_retry: None,
            air_heard: None,
            bells: None,
            chime: None,
            ringing: Arc::default(),
            cur: None,
            queued: None,
            fading: None,
            leaving: Vec::new(),
            hushing: None,
            peek: None,
            hand: None,
            volume: 0.64,
            speed: 1.0,
            gen: 0,
            end_reported: true,
            ab: None,
            skip_silence: false,
            skipped: None,
            normalize: false,
            measured: Arc::new(Mutex::new(Vec::new())),
            planned: Planned::default(),
        }
    }

    fn report(&self, msg: String) {
        self.shared.lock().unwrap().error = Some(msg);
        (self.repaint)();
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        crate::audio::boost_thread();
        loop {
            let armed = self.queued.as_ref().is_some_and(|q| q.armed.is_some());
            let quiet = self.hushing.is_some() || !self.leaving.is_empty();
            let quiet = quiet || self.peek.is_some() || self.hand.is_some();
            let busy = self.fading.is_some() || self.ab.is_some() || armed || quiet;
            match rx.recv_timeout(if busy { FAST_TICK } else { TICK }) {
                Ok(cmd) => self.handle(cmd),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.settle();
            self.watch_peek();
            self.feed_hand();
            self.apply_measured();
            self.take_plans();
            self.follow_devices();
            self.wrap_loop();
            let silent = self.tail_is_silent();
            let switched = self.switch(silent);
            self.fade_step();
            self.publish(switched);
            self.sync_air();
        }
    }

    /// Ortam sesleri kendi sink'inde, müzikten bağımsız sürer; ekolayzer ve efektler onlara dokunmaz
    fn sync_air(&mut self) {
        let music = match &self.cur {
            Some(_) if self.held() => true,
            Some(c) if c.sink.is_paused() || self.hushing.is_some() => false,
            Some(c) if !c.sink.empty() => {
                self.air_heard = Some(Instant::now());
                true
            }
            // sıradaki parça yüklenirken yağmur dinmesin
            _ => self.air_heard.is_some_and(|t| t.elapsed() < AIR_LINGER),
        };
        self.air.follow(music);
        if let Some(s) = &self.air_sink {
            s.set_volume(self.volume);
            if !self.air.wanted() && self.air.silent() {
                s.stop();
                self.air_sink = None;
            }
            return;
        }
        let waiting = self.air_retry.is_some_and(|t| t.elapsed() < AIR_RETRY);
        if !self.air.wanted() || waiting {
            return;
        }
        match self.new_sink() {
            Ok(s) => {
                s.set_volume(self.volume);
                let seed = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(1, |d| d.subsec_nanos());
                s.append(AirSource::new(self.air.clone(), seed));
                self.air_sink = Some(s);
                self.air_retry = None;
            }
            Err(_) => self.air_retry = Some(Instant::now()),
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

    /// Kulaklık takıldı/çıkarıldı: ses, varsayılan (ya da seçilen) cihazın olduğu yere taşınır
    fn follow_devices(&mut self) {
        if self.polled.elapsed() < DEVICE_POLL {
            return;
        }
        self.polled = Instant::now();
        let Some(out) = &self.out else { return };
        let (moved, lost) = if self.device.is_empty() {
            let now = default_device_name();
            let moved = now.is_some() && now != out.default_name;
            let gone = |n: &String| !device_exists(n);
            (moved, moved && out.default_name.as_ref().is_some_and(gone))
        } else {
            // seçilen cihaz çıkınca varsayılana düşülür, geri gelince ona dönülür
            let on_it = out.name.as_deref() == Some(self.device.as_str());
            let there = device_named(&self.device) && (on_it || device_exists(&self.device));
            (there != on_it, on_it && !there)
        };
        if !moved {
            return;
        }
        if lost && self.playing() && self.pause_unplugged {
            // kulaklıktaki müzik birdenbire hoparlörden yükselmesin
            self.peek = None;
            self.hand = None;
            self.sinks().for_each(Sink::pause);
            self.shared.lock().unwrap().unplugged = true;
            (self.repaint)();
        }
        self.reopen();
    }

    /// Çıkışı yeniden aç; çalan ve hazırlanan parçayı kaldığı yerden yeni cihaza taşı
    fn reopen(&mut self) {
        let playing = self.playing();
        self.peek = None;
        self.hand = None;
        self.hushing = None;
        self.leaving.clear();
        let old = self.cur.take().map(|c| (c.clip.clone(), c.pos.get(), !playing));
        if let Some(f) = self.fading.take() {
            f.sink.stop();
        }
        let queued = self.queued.take();
        self.air_sink = None;
        let bells = self.bells.take().is_some();
        self.out = None;
        if bells {
            self.ring_bells();
        }
        let Some((clip, at, paused)) = old else { return };
        match self.start(clip, at, true) {
            Ok(()) => {
                if paused {
                    if let Some(c) = &self.cur {
                        c.sink.pause();
                    }
                }
                if let Some(q) = queued {
                    self.enqueue(q.gen, q.clip, q.fade, q.auto);
                }
            }
            Err(e) => self.report(e),
        }
    }

    fn ring_bells(&mut self) {
        match self.new_sink() {
            Ok(s) => {
                s.set_volume(self.volume);
                s.append(Bells::new(self.ringing.clone()));
                self.bells = Some(s);
            }
            Err(e) => self.report(e),
        }
    }

    // ---------- kaynaklar

    /// `at`: başlanacak saniye; `mix` varsa yeri o belirler
    fn decode(&self, clip: &Clip, at: f64, mix: Option<&Mix>) -> Result<SymSource, String> {
        self.decode_with(self.gain_of(clip), clip, at, mix)
    }

    fn decode_with(&self, gain: f32, clip: &Clip, at: f64, mix: Option<&Mix>) -> Result<SymSource, String> {
        let fx = clip.own.as_ref().map_or(&self.fx, |l| &l.fx).clone();
        let data = clip.data.clone();
        // symphonia bozuk/beklenmedik veride panic atabilir; yakalayıp hata göster
        match panic::catch_unwind(AssertUnwindSafe(|| match mix {
            Some(m) => SymSource::new_deck(data, fx, gain, m.deck()),
            None => SymSource::new(data, fx, gain, at),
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
                if let Some(a) = &q.armed {
                    a.pos.set_gain(gain);
                }
            }
        }
    }

    fn chain(&self, src: SymSource, clip: &Clip) -> TapSource<EqSource<SymSource>> {
        let eq = clip.own.as_ref().map_or(&self.eq, |l| &l.eq).clone();
        TapSource::new(EqSource::new(src, eq), self.tap.clone())
    }

    /// Ses kartı önündeki hız katmanı; kendi sesi olan parçanın hızı çözücüsündedir
    fn speed_of(&self, clip: &Clip) -> f32 {
        match clip.own {
            Some(_) => 1.0,
            None => self.speed,
        }
    }

    /// `open`: ses hemen tam gelsin; değilse yumuşakça açılır
    fn start(&mut self, clip: Clip, at: Duration, open: bool) -> Result<(), String> {
        let source = self
            .decode(&clip, at.as_secs_f64(), None)
            .map_err(|e| tf!("ses çözülemedi: {}", "couldn't decode audio: {}", e))?;
        let sink = self.new_sink()?;
        sink.set_volume(self.volume);
        sink.set_speed(self.speed_of(&clip));
        let (pos, total) = (source.pos_handle(), pick_total(clip.dur, source.total()));
        let gate = Gate::new(open);
        sink.append(GateSource::new(self.chain(source, &clip), gate.clone()));
        gate.open();
        self.cur = Some(Playing {
            sink,
            gate,
            pos,
            total,
            clip,
        });
        Ok(())
    }

    fn enqueue(&mut self, gen: u64, clip: Clip, fade: Duration, auto: bool) {
        let source = match self.decode(&clip, 0.0, None) {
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
        let auto = auto && c.total.is_some();
        let fade = if auto && fade.is_zero() { PLAIN_FADE } else { fade };
        if let (true, Some(total)) = (auto, c.total) {
            let (out, now, next) = (self.planned.clone(), c.clip.clone(), clip.clone());
            let (after, total, plain) = (self.gen, total.as_secs_f64(), fade.as_secs_f64());
            let _ = thread::Builder::new().name("dj".into()).spawn(move || {
                let mix = panic::catch_unwind(AssertUnwindSafe(|| dj::prepare(&now, total, &next, plain)));
                out.lock().unwrap().push((after, gen, mix.ok().flatten()));
            });
        }
        // hız katmanı sink'in tamamına uygulanır: hızları ayrıysa aynı sink'e konamaz
        let alike = self.speed_of(&c.clip) == self.speed_of(&clip);
        let source = if (fade.is_zero() || c.total.is_none()) && alike {
            // boşluksuz: aynı sink'in sırasına ekle, rodio arka arkaya çalar
            c.sink
                .append(GateSource::new(self.chain(source, &clip), c.gate.clone()));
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
            auto,
            plan: None,
            armed: None,
        });
    }

    fn sinks(&self) -> impl Iterator<Item = &Sink> {
        let armed = self.queued.iter().filter_map(|q| q.armed.as_ref());
        self.cur
            .iter()
            .map(|c| &c.sink)
            .chain(self.fading.iter().map(|f| &f.sink))
            .chain(armed.map(|a| &a.sink))
    }

    // ---------- otomatik DJ

    fn take_plans(&mut self) {
        for (after, gen, mix) in self.planned.lock().unwrap().drain(..) {
            if let Some(q) = self.queued.as_mut().filter(|q| q.gen == gen) {
                if after == self.gen {
                    q.plan = mix;
                }
            }
        }
    }

    /// Geçiş yaklaştıysa sıradaki parçayı kur: sessizce bekler, eski parça `out_at`e gelince kendiliğinden başlar
    fn arm(&mut self) {
        let (Some(c), Some(q)) = (&self.cur, &self.queued) else {
            return;
        };
        let pos = c.pos.get().as_secs_f64();
        let Some(mix) = q.plan.and_then(|m| m.from_pos(pos)) else {
            return;
        };
        let busy = q.armed.is_some() || self.fading.is_some() || self.ab.is_some();
        if busy || c.sink.is_paused() || self.hushing.is_some() || mix.out_at - pos > ARM {
            return;
        }
        let next = q.clip.clone();
        let made = self
            .decode(&next, 0.0, Some(&mix))
            .and_then(|s| Ok((s, self.new_sink()?)));
        let speed = self.speed_of(&next);
        let made = made.map(|(s, sink)| (s.pos_handle(), self.chain(s, &next), sink));
        let (Some(c), Some(q)) = (&self.cur, &mut self.queued) else {
            return;
        };
        match made {
            Ok((pos, source, sink)) => {
                let (cue, gate) = (c.pos.cue(mix.out_at), Gate::new(true));
                sink.set_volume(self.volume);
                sink.set_speed(speed);
                let source = CueSource::new(source, Some(cue.clone()));
                sink.append(GateSource::new(source, gate.clone()));
                c.pos.set_lane(Some(mix.out_lane()));
                q.armed = Some(Armed {
                    sink,
                    gate,
                    cue,
                    pos,
                    mix,
                });
            }
            Err(_) => q.plan = None, // sade geçişle sürer
        }
    }

    fn disarm(&mut self) {
        if let Some(a) = self.queued.as_mut().and_then(|q| q.armed.take()) {
            a.sink.stop();
            if let Some(c) = &self.cur {
                c.pos.set_lane(None);
            }
        }
    }

    /// Hepsini bırak; çalan ses yumuşakça susar
    fn stop_all(&mut self) {
        self.disarm();
        self.peek_away(false);
        self.hand = None;
        if let Some(c) = self.cur.take() {
            self.let_go(c.sink, c.gate);
        }
        if let Some(f) = self.fading.take() {
            self.let_go(f.sink, f.gate);
        }
        self.queued = None;
        self.hushing = None;
        self.ab = None;
        self.end_reported = true;
    }

    // ---------- yumuşak susma

    fn gates(&self) -> impl Iterator<Item = &Arc<Gate>> {
        let armed = self.queued.iter().filter_map(|q| q.armed.as_ref());
        self.cur
            .iter()
            .map(|c| &c.gate)
            .chain(self.fading.iter().map(|f| &f.gate))
            .chain(armed.map(|a| &a.gate))
    }

    /// Kullanıcı gözüyle müzik çalıyor mu: önizleme beklemesi duraklatma sayılmaz
    fn playing(&self) -> bool {
        let on = |c: &Playing| !c.sink.is_paused() && self.hushing.is_none();
        self.held() || self.cur.as_ref().is_some_and(on)
    }

    /// Müzik önizleme bitsin ya da plak bırakılsın diye bekletiliyor
    fn held(&self) -> bool {
        self.peek.as_ref().is_some_and(|p| p.resume) || self.hand.as_ref().is_some_and(|h| h.resume)
    }

    fn hush(&mut self) {
        self.gates().for_each(|g| g.close());
        self.hushing = Some(Instant::now());
    }

    fn unhush(&mut self) {
        self.hushing = None;
        self.gates().for_each(|g| g.open());
        self.sinks().for_each(Sink::play);
    }

    fn set_playing(&mut self, on: bool) {
        if let Some(h) = &mut self.hand {
            h.resume = on; // plak elde: bırakınca belli olur
        } else if self.peek.is_some() {
            // önizleme kapanırken müzik de istenen hale geçer
            self.peek_away(on);
        } else if on {
            self.unhush();
        } else if self.playing() {
            self.hush();
        }
    }

    /// Sink'i, sesi kısıldıktan sonra bırak
    fn let_go(&mut self, sink: Sink, gate: Arc<Gate>) {
        if !sink.is_paused() && !sink.empty() {
            gate.close();
            self.leaving.push((sink, gate, Instant::now()));
        }
    }

    /// Sesi tamamen kısılanları durdur, bırakılanları kapat
    fn settle(&mut self) {
        let done = |g: &Gate, t: &Instant| g.is_shut() || t.elapsed() >= HUSH_MAX;
        self.leaving.retain(|(_, g, t)| !done(g, t));
        if self.hushing.is_some_and(|t| self.gates().all(|g| done(g, &t))) {
            self.hushing = None;
            self.sinks().for_each(Sink::pause);
        }
    }

    // ---------- önizleme

    fn start_peek(&mut self, clip: Clip, at: f64, len: f64, gain: f32) -> Result<(), String> {
        let resume = match self.peek.take() {
            Some(old) => {
                self.let_go(old.sink, old.gate);
                old.resume
            }
            None => {
                let playing = self.playing();
                if playing {
                    self.hush();
                }
                playing
            }
        };
        let made = self
            .decode_with(gain, &clip, at, None)
            .and_then(|s| Ok((s, self.new_sink()?)));
        let (source, sink) = match made {
            Ok(m) => m,
            Err(e) => {
                if resume {
                    self.unhush();
                }
                return Err(e);
            }
        };
        let (pos, gate) = (source.pos_handle(), Gate::new(false));
        sink.set_volume(self.volume);
        sink.set_speed(self.speed_of(&clip));
        sink.append(GateSource::new(self.chain(source, &clip), gate.clone()));
        gate.open();
        self.peek = Some(Peek {
            id: clip.id,
            sink,
            gate,
            pos,
            end: at + len,
            leaving: false,
            resume,
        });
        Ok(())
    }

    /// Önizlemeyi kapat; `resume`: müzik sürsün
    fn peek_away(&mut self, resume: bool) {
        let Some(p) = self.peek.take() else { return };
        self.let_go(p.sink, p.gate);
        if resume {
            self.unhush();
        }
    }

    /// Bölümün sonuna gelindiyse yumuşakça kapat
    fn watch_peek(&mut self) {
        let Some(p) = &mut self.peek else { return };
        let left = p.end - p.pos.get().as_secs_f64();
        if !p.leaving && left <= gate::CLOSE.as_secs_f64() {
            p.leaving = true;
            p.gate.close();
        }
        if p.sink.empty() || (p.leaving && p.gate.is_shut()) {
            let resume = p.resume;
            self.peek_away(resume);
            (self.repaint)();
        }
    }

    // ---------- plağı elle çevirme

    fn grab(&mut self, scratch: Arc<Scratch>) {
        let Some(id) = self.cur.as_ref().map(|c| c.clip.id) else {
            return;
        };
        if self.hand.is_some() {
            return;
        }
        let resume = self.playing();
        let Ok(sink) = self.new_sink() else { return };
        self.peek_away(false);
        if resume {
            self.hush();
        }
        let gate = Gate::new(true);
        let level = crate::loudness::cached(id).filter(|_| self.normalize);
        sink.set_volume(self.volume * level.map_or(1.0, |(l, p)| crate::loudness::gain_for(l, p)));
        sink.append(GateSource::new(ScratchSource::new(scratch.clone()), gate.clone()));
        self.hand = Some(Hand {
            scratch,
            sink,
            gate,
            resume,
        });
        self.feed_hand();
    }

    /// Elin gittiği yer çözülmemişse arka planda çöz
    fn feed_hand(&self) {
        let (Some(h), Some(c)) = (&self.hand, &self.cur) else {
            return;
        };
        if h.scratch.wants_part() {
            let (s, data) = (h.scratch.clone(), c.clip.data.clone());
            let _ = thread::Builder::new().name("scratch".into()).spawn(move || {
                let _ = panic::catch_unwind(AssertUnwindSafe(|| s.load(&data)));
            });
        }
    }

    fn release(&mut self, at: Duration) {
        let Some(h) = self.hand.take() else { return };
        self.let_go(h.sink, h.gate);
        self.seek(at);
        if h.resume {
            self.unhush();
        }
    }

    /// Çalan parçanın sesi değişti: yeni sesiyle aynı yerden, kısa bir geçişle sürer
    fn change_own(&mut self, id: u64, own: Option<Arc<Live>>) {
        let same = |c: &Clip| match (&c.own, &own) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        // hazırlanan sıradaki eski sesle çözülmüştür
        if self
            .queued
            .as_ref()
            .is_some_and(|q| q.clip.id == id && !same(&q.clip))
        {
            self.disarm();
            self.queued = None;
        }
        let playing = self.playing();
        let Some(c) = self.cur.take_if(|c| c.clip.id == id && !same(&c.clip)) else {
            return;
        };
        self.disarm();
        self.queued = None; // eski sink'e eklenmiş olabilir
        let mut clip = c.clip.clone();
        clip.own = own;
        let at = c.pos.get();
        self.let_go(c.sink, c.gate);
        match self.start(clip, at, false) {
            Ok(()) if !playing || self.held() => self.sinks().for_each(Sink::pause),
            Ok(()) => {}
            Err(e) => self.report(e),
        }
    }

    // ---------- komutlar

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Load { gen, clip } => {
                self.stop_all();
                self.gen = gen;
                self.shared.lock().unwrap().ended = None;
                match self.start(clip, Duration::ZERO, true) {
                    Ok(()) => self.end_reported = false,
                    Err(e) => self.report(e),
                }
            }
            Cmd::QueueNext {
                after,
                gen,
                clip,
                fade,
                auto,
            } => {
                // bu arada başka parça başladıysa eski hazırlık geçersiz
                if after == self.gen && self.cur.is_some() && self.queued.is_none() {
                    self.enqueue(gen, clip, fade, auto);
                }
            }
            Cmd::ClearQueued => {
                // sink'e eklenmiş olanı geri alamayız; o durumda bırak, parça bitince yine geçilir
                if self.queued.as_ref().is_some_and(|q| !q.appended()) {
                    self.disarm();
                    self.queued = None;
                }
            }
            Cmd::Toggle => self.set_playing(!self.playing()),
            Cmd::Play => self.set_playing(true),
            Cmd::Pause => self.set_playing(false),
            Cmd::Seek(to) => self.seek(to),
            Cmd::Volume(v) => {
                self.volume = v;
                if let Some(s) = &self.bells {
                    s.set_volume(v);
                }
                if let Some(p) = &self.peek {
                    p.sink.set_volume(v);
                }
                // elle ayarlanan geçişte (crossfade) sesi fade_step verir
                if self.fading.as_ref().map_or(true, |f| f.until.is_some()) {
                    self.sinks().for_each(|s| s.set_volume(v));
                }
            }
            Cmd::Speed(v) => {
                self.speed = v.clamp(0.5, 2.0);
                if let Some(c) = &self.cur {
                    c.sink.set_speed(self.speed_of(&c.clip));
                }
                if let Some(f) = self.fading.as_ref().filter(|f| !f.own) {
                    f.sink.set_speed(self.speed);
                }
                if let Some((q, a)) = self.queued.as_ref().and_then(|q| Some((q, q.armed.as_ref()?))) {
                    a.sink.set_speed(self.speed_of(&q.clip));
                }
            }
            Cmd::Stop => self.stop_all(),
            Cmd::Loop(ab) => {
                self.ab = ab.filter(|(a, b)| *b > *a + Duration::from_millis(300));
                if self.ab.is_some() {
                    self.disarm();
                }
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
            Cmd::Own { id, own } => self.change_own(id, own),
            Cmd::Peek { clip, at, len, gain } => {
                if let Err(e) = self.start_peek(clip, at, len, gain) {
                    self.report(e);
                }
            }
            Cmd::PeekStop => {
                let resume = self.held();
                self.peek_away(resume);
            }
            Cmd::Grab(s) => self.grab(s),
            Cmd::Release(at) => self.release(at),
            Cmd::PauseUnplugged(on) => self.pause_unplugged = on,
            Cmd::Bells(on) => {
                self.ringing.store(on, Relaxed);
                self.bells = None;
                if on {
                    self.ring_bells();
                }
            }
            Cmd::Chime(t) => match self.new_sink() {
                Ok(s) => {
                    // kısık müzikte de duyulsun
                    s.set_volume(self.volume.max(0.25));
                    s.append(Chime::new(t));
                    self.chime = Some(s);
                }
                Err(e) => self.report(e),
            },
            Cmd::Device(name) => {
                if name != self.device {
                    self.device = name;
                    self.reopen();
                }
            }
        }
    }

    fn seek(&mut self, to: Duration) {
        // geçiş planı yeni yere göre baştan kurulur
        self.disarm();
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
        self.arm();
        let go = match (&self.cur, &self.queued) {
            (Some(c), Some(q)) if q.armed.is_some() => {
                if let Some(a) = &q.armed {
                    if a.cue.started() {
                        return self.start_mix();
                    }
                    if c.sink.empty() {
                        a.cue.go(); // eski parça beklenenden erken bitti
                    }
                }
                Go::No
            }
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
            (Some(c), Some(q)) if !c.sink.is_paused() && self.hushing.is_none() => {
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
                c.sink.set_speed(self.speed_of(&q.clip));
                self.cur = Some(Playing {
                    sink: c.sink,
                    gate: c.gate,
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
                sink.set_speed(self.speed_of(&q.clip));
                let gate = Gate::new(true);
                sink.append(GateSource::new(self.chain(source, &q.clip), gate.clone()));
                if let Some(f) = self.fading.take() {
                    f.sink.stop();
                }
                if let Some(old) = self.cur.take() {
                    if fade.is_zero() {
                        old.sink.stop();
                    } else {
                        self.fading = Some(Fading {
                            sink: old.sink,
                            gate: old.gate,
                            own: old.clip.own.is_some(),
                            start: Instant::now(),
                            dur: fade,
                            until: None,
                        });
                    }
                }
                if self.fading.is_none() {
                    sink.set_volume(self.volume);
                }
                self.cur = Some(Playing {
                    sink,
                    gate,
                    pos: q.pos,
                    total: q.total,
                    clip: q.clip,
                });
                self.switched_to(q.gen);
                true
            }
        }
    }

    /// Bekleyen parça başladı: artık çalan o; eskisi kendi eğrisiyle söner
    fn start_mix(&mut self) -> bool {
        let (Some(old), Some(mut q)) = (self.cur.take(), self.queued.take()) else {
            return false;
        };
        let Some(a) = q.armed.take() else { return false };
        if old.sink.is_paused() {
            a.sink.pause();
        }
        self.fading = Some(Fading {
            sink: old.sink,
            gate: old.gate,
            own: old.clip.own.is_some(),
            start: Instant::now(),
            dur: Duration::from_secs_f64(a.mix.len),
            until: Some((old.pos, a.mix.out_at + a.mix.len)),
        });
        self.cur = Some(Playing {
            sink: a.sink,
            gate: a.gate,
            pos: a.pos,
            total: q.total,
            clip: q.clip,
        });
        self.switched_to(q.gen);
        true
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
        if let Some((pos, end)) = &f.until {
            if f.sink.empty() || pos.get().as_secs_f64() >= *end {
                f.sink.stop();
                self.fading = None;
            }
            return;
        }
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
            sh.status.mixing = self.fading.as_ref().is_some_and(|f| f.until.is_some());
            sh.status.peek = self
                .peek
                .as_ref()
                .filter(|p| !p.leaving)
                .map(|p| (p.id, p.pos.get().as_secs_f64()));
            let pos = self.cur.as_ref().map_or(0.0, |c| c.pos.get().as_secs_f64());
            sh.status.mix = self.queued.as_ref().and_then(|q| {
                let armed = q.armed.as_ref().map(|a| a.mix);
                armed.or_else(|| q.plan.and_then(|m| m.from_pos(pos)))
            });
            match &self.cur {
                Some(c) => {
                    sh.status.pos = c.pos.get();
                    sh.status.total = c.total;
                    sh.status.paused = !self.playing();
                    sh.status.active = !c.sink.empty();
                    // duraklatılırken ya da önizleme sırasında bitti: sürdürülünce bildirilir
                    let waits = c.sink.is_paused() || self.hushing.is_some() || self.held();
                    if c.sink.empty() && !waits && !self.end_reported {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_output_goes_around() {
        let l = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let all = l(&["Ekran", "Hoparlör", "Kulaklık"]);
        assert_eq!(after(&all, &[], Some("Hoparlör")).as_deref(), Some("Kulaklık"));
        assert_eq!(after(&all, &[], Some("Kulaklık")).as_deref(), Some("Ekran"));
        // seçilen ikisi arasında gidip gelir; seçilenlerden değilse ilkine
        let two = l(&["Kulaklık", "Hoparlör"]);
        assert_eq!(after(&all, &two, Some("Hoparlör")).as_deref(), Some("Kulaklık"));
        assert_eq!(after(&all, &two, Some("Kulaklık")).as_deref(), Some("Hoparlör"));
        assert_eq!(after(&all, &two, None).as_deref(), Some("Hoparlör"));
        // seçilenlerden biri takılı değilse hepsinde gezer
        assert_eq!(
            after(&all, &l(&["Araba", "Hoparlör"]), Some("Hoparlör")).as_deref(),
            Some("Kulaklık")
        );
        assert_eq!(after(&l(&["Hoparlör"]), &[], Some("Hoparlör")), None);
        assert_eq!(after(&[], &[], None), None);
    }
}
