//! Rust, continuer.rs, pencere gizliyken (tepsi) arayüz çalışmasa da sıradaki parçaya geçen arka plan iş parçacığı

use crate::player::Player;
use crate::sc::{Sc, Track};
use crate::util::pick_next;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Arayüz bu kadar süre kare çizmediyse "uyuyor" sayılır.
const UI_STALE: Duration = Duration::from_secs(2);

pub struct Shared {
    pub queue: Arc<Vec<Track>>,
    pub cur: Option<usize>,
    pub gen: u64,
    pub shuffle: bool,
    pub repeat_all: bool,
    pub repeat_one: bool,
    /// uyku zamanlayıcısı "parça bitince" modunda
    pub stop_after_track: bool,
    pub ui_alive: Instant,
    /// arayüz uyurken medya tuşundan gelen "sonraki" isteği
    pub skip_next: bool,
    /// devam ettirici yeni bir parça başlattı; arayüz uyanınca bunu benimser
    pub advanced: bool,
}

pub struct Continuer {
    pub shared: Arc<Mutex<Shared>>,
}

impl Continuer {
    pub fn new(sc: Arc<Sc>, player: Player) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            queue: Arc::new(Vec::new()),
            cur: None,
            gen: 0,
            shuffle: false,
            repeat_all: false,
            repeat_one: false,
            stop_after_track: false,
            ui_alive: Instant::now(),
            skip_next: false,
            advanced: false,
        }));
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("continuer".into())
            .spawn(move || run(s, sc, player));
        Self { shared }
    }
}

fn run(shared: Arc<Mutex<Shared>>, sc: Arc<Sc>, player: Player) {
    let mut rng = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(7)
        | 1;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        // ne yapılacağına karar ver (kilit kısa tutulur)
        let job = {
            let mut sh = shared.lock().unwrap();
            if sh.ui_alive.elapsed() < UI_STALE {
                continue; // arayüz uyanık: işi o yapar
            }
            let ended = player.peek_ended() == Some(sh.gen);
            let skip = std::mem::take(&mut sh.skip_next);
            if !(ended || skip) {
                continue;
            }
            if ended && sh.stop_after_track {
                sh.stop_after_track = false;
                continue;
            }
            let Some(cur) = sh.cur else { continue };
            let next = if ended && sh.repeat_one {
                Some(cur)
            } else {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                let playable: Vec<bool> = sh.queue.iter().map(Track::is_playable).collect();
                pick_next(&playable, cur, sh.shuffle, sh.repeat_all, rng)
            };
            let Some(i) = next else { continue };
            let track = sh.queue[i].clone();
            sh.gen += 1;
            sh.cur = Some(i);
            sh.advanced = true;
            (sh.gen, track)
        };
        let (gen, track) = job;
        player.stop();
        let (progress, cancel) = (AtomicU32::new(0), AtomicBool::new(false));
        if let Ok(bytes) = sc.fetch_audio(&track, &progress, &cancel) {
            // bu arada arayüz uyanıp başka bir parça başlattıysa eski işi bırak
            if shared.lock().unwrap().gen == gen {
                player.load(gen, bytes);
            }
        }
    }
}
