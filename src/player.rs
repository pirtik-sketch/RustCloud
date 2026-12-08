//! Rust, player.rs, rodio 0.20 ses thread'i — OutputStream !Send olduğu için kendi thread'inde yaşar

use crate::audio::SymSource;
use crate::eq::{EqShared, EqSource};
use crate::viz::{Tap, TapSource};
use rodio::{OutputStream, Sink};
use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

const TICK: Duration = Duration::from_millis(100);

enum Cmd {
    Load { gen: u64, bytes: Vec<u8> },
    Toggle,
    Play,
    Pause,
    Seek(Duration),
    Volume(f32),
    Stop,
}

#[derive(Clone, Default)]
pub struct Status {
    /// Şu an sink'te olan parçanın nesli (UI'daki gen ile eşleşmeli)
    pub gen: u64,
    pub pos: Duration,
    pub paused: bool,
    pub active: bool,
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
}

impl Player {
    pub fn new(repaint: Repaint, eq: Arc<EqShared>, tap: Arc<Tap>) -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let thread_shared = shared.clone();
        thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let crash_shared = thread_shared.clone();
                let crash_repaint = repaint.clone();
                if let Err(p) =
                    panic::catch_unwind(AssertUnwindSafe(|| run(rx, thread_shared, repaint, eq, tap)))
                {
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
        Self { tx, shared }
    }

    pub fn load(&self, gen: u64, bytes: Vec<u8>) {
        let _ = self.tx.send(Cmd::Load { gen, bytes });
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

fn run(rx: Receiver<Cmd>, shared: Arc<Mutex<Shared>>, repaint: Repaint, eq: Arc<EqShared>, tap: Arc<Tap>) {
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

    let mut sink: Option<Sink> = None;
    let mut volume = 0.64_f32;
    let mut gen = 0_u64;
    let mut end_reported = true;

    loop {
        match rx.recv_timeout(TICK) {
            Ok(Cmd::Load { gen: g, bytes }) => {
                if let Some(old) = sink.take() {
                    old.stop();
                }
                gen = g;
                end_reported = true;
                shared.lock().unwrap().ended = None;
                // symphonia bozuk/beklenmedik veride panic atabilir; yakalayıp hata göster
                let decoded = panic::catch_unwind(AssertUnwindSafe(|| SymSource::new(bytes)));
                let decoded = match decoded {
                    Ok(r) => r,
                    Err(p) => Err(tf!("çözücü çöktü: {}", "decoder crashed: {}", panic_text(&p))),
                };
                match decoded {
                    Ok(source) => match Sink::try_new(&handle) {
                        Ok(s) => {
                            s.set_volume(volume);
                            s.append(TapSource::new(EqSource::new(source, eq.clone()), tap.clone()));
                            sink = Some(s);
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
            Ok(Cmd::Toggle) => {
                if let Some(s) = &sink {
                    if s.is_paused() {
                        s.play();
                    } else {
                        s.pause();
                    }
                }
            }
            Ok(Cmd::Play) => {
                if let Some(s) = &sink {
                    s.play();
                }
            }
            Ok(Cmd::Pause) => {
                if let Some(s) = &sink {
                    s.pause();
                }
            }
            Ok(Cmd::Seek(to)) => {
                if let Some(s) = &sink {
                    if let Err(e) = s.try_seek(to) {
                        report(tf!("ileri/geri sarılamadı: {:?}", "seek failed: {:?}", e));
                    }
                }
            }
            Ok(Cmd::Volume(v)) => {
                volume = v;
                if let Some(s) = &sink {
                    s.set_volume(v);
                }
            }
            Ok(Cmd::Stop) => {
                if let Some(s) = sink.take() {
                    s.stop();
                }
                end_reported = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        let mut ended_now = false;
        {
            let mut sh = shared.lock().unwrap();
            sh.status.gen = gen;
            match &sink {
                Some(s) => {
                    sh.status.pos = s.get_pos();
                    sh.status.paused = s.is_paused();
                    sh.status.active = !s.empty();
                    if s.empty() && !end_reported {
                        end_reported = true;
                        sh.ended = Some(gen);
                        ended_now = true;
                    }
                }
                None => {
                    sh.status.pos = Duration::ZERO;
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
