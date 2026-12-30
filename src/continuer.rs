//! Rust, continuer.rs, arka plan iş parçacığı:
//! 1) çalan parça bitmeden ~30 sn önce sıradakini indirip ses thread'ine hazırlar (boşluksuz/geçişli çalma),
//!    ses thread'i geçince yeni parçayı benimser;
//! 2) pencere gizliyken (tepsi) arayüz çalışmasa da parça bitince sıradakine geçer;
//! 3) kullanıcı başka pencereye bakarken parça değişince bildirim ister.

use crate::newyear;
use crate::notify::Notifier;
use crate::player::Player;
use crate::sc::{Sc, Track};
use crate::stats::local_now;
use crate::util::pick_next;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Arayüz bu kadar süre kare çizmediyse "uyuyor" sayılır.
const UI_STALE: Duration = Duration::from_secs(2);
/// Sıradaki parçayı bitişten bu kadar (+ geçiş süresi) önce hazırlamaya başla
const PREFETCH_LEAD: Duration = Duration::from_secs(30);
/// Otomatik DJ geçişi parçanın sonundan ~1 dk önce bile başlayabilir; indirme ve çözümleme de zaman alır
const DJ_LEAD: Duration = Duration::from_secs(85);

/// Hazırlanan sıradaki parça
#[derive(Clone, Copy, PartialEq)]
pub struct Plan {
    /// hazırlık hangi parça çalarken yapıldı
    pub base_gen: u64,
    /// geçince parçanın alacağı nesil
    pub next_gen: u64,
    pub idx: usize,
    pub track_id: u64,
}

pub struct Shared {
    pub queue: Arc<Vec<Track>>,
    pub cur: Option<usize>,
    pub gen: u64,
    pub repeat_all: bool,
    pub repeat_one: bool,
    /// uyku zamanlayıcısı "parça bitince" modunda
    pub stop_after_track: bool,
    pub ui_alive: Instant,
    /// arayüz uyurken medya tuşundan gelen "sonraki" isteği
    pub skip_next: bool,
    /// devam ettirici yeni bir parçaya geçti; arayüz uyanınca bunu benimser
    pub advanced: bool,
    pub plan: Option<Plan>,
    /// geçiş süresi (0 = boşluksuz)
    pub fade: Duration,
    /// geçişleri otomatik DJ planlasın
    pub auto_dj: bool,
    /// disk önbelleğinde tutulacak parça sayısı (0 = kapalı)
    pub cache_keep: usize,
    /// indirirken ses seviyesi de ölçülsün
    pub normalize: bool,
    /// parça değişince bildirim gösterilsin
    pub notify: bool,
    /// uyku zamanlayıcısının vakti; arayüz uyuyorsa burada durdurulur
    pub sleep_at: Option<Instant>,
    /// müzik burada durduruldu; arayüz uyanınca haberi alır
    pub slept: bool,
    /// gece yarısı yeni yıla girilince haber verilsin
    pub new_year: bool,
    /// kullanıcı şu an uygulamaya bakıyor
    pub focused: bool,
}

pub struct Continuer {
    pub shared: Arc<Mutex<Shared>>,
}

impl Continuer {
    pub fn new(sc: Arc<Sc>, player: Player, notifier: Notifier) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            queue: Arc::new(Vec::new()),
            cur: None,
            gen: 0,
            repeat_all: false,
            repeat_one: false,
            stop_after_track: false,
            ui_alive: Instant::now(),
            skip_next: false,
            advanced: false,
            plan: None,
            fade: Duration::ZERO,
            auto_dj: false,
            cache_keep: 0,
            normalize: false,
            notify: false,
            sleep_at: None,
            slept: false,
            new_year: false,
            focused: true,
        }));
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("continuer".into())
            .spawn(move || run(s, sc, player, notifier));
        Self { shared }
    }
}

/// Sıradaki parçanın indeksi (tek tekrar modunda aynı parça)
/// Karıştırma sırayı baştan dizdiği için burada yalnızca bir sonrakine bakılır.
fn pick(sh: &Shared, cur: usize, ended_or_auto: bool) -> Option<usize> {
    if ended_or_auto && sh.repeat_one {
        return Some(cur);
    }
    let playable: Vec<bool> = sh.queue.iter().map(Track::is_playable).collect();
    pick_next(&playable, cur, sh.repeat_all)
}

fn run(shared: Arc<Mutex<Shared>>, sc: Arc<Sc>, player: Player, notifier: Notifier) {
    // bildirimi gösterilmiş (ya da gerek görülmemiş) son parça
    let mut told = 0u64;
    let mut clock = local_now();
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let st = player.status();

        // --- uyku zamanlayıcısı, pencere gizliyken
        let asleep = {
            let mut sh = shared.lock().unwrap();
            let due = sh.sleep_at.is_some_and(|t| Instant::now() >= t);
            let due = due && sh.ui_alive.elapsed() >= UI_STALE;
            if due {
                sh.sleep_at = None;
                sh.slept = true;
            }
            due
        };
        if asleep {
            player.pause();
            player.air().set_mode(false, false);
        }

        // --- gece yarısı: pencere arkadaysa ya da gizliyse yeni yılı bildirimle kutla
        let before = std::mem::replace(&mut clock, local_now());
        if let Some(year) = newyear::turned(before, clock) {
            let sh = shared.lock().unwrap();
            if sh.new_year && (!sh.focused || sh.ui_alive.elapsed() >= UI_STALE) {
                notifier.new_year(year);
            }
        }

        // --- 1) ses thread'i hazırlanan parçaya geçtiyse benimse
        {
            let mut sh = shared.lock().unwrap();
            if let Some(plan) = sh.plan {
                if st.gen == plan.next_gen && sh.gen == plan.base_gen {
                    sh.gen = plan.next_gen;
                    // sıra bu arada değiştiyse parçayı kimliğinden bul
                    let idx = if sh.queue.get(plan.idx).map(|t| t.id) == Some(plan.track_id) {
                        Some(plan.idx)
                    } else {
                        sh.queue.iter().position(|t| t.id == plan.track_id)
                    };
                    sh.cur = idx.or(sh.cur);
                    sh.plan = None;
                    sh.advanced = true;
                } else if sh.gen != plan.base_gen && sh.gen != plan.next_gen {
                    // arayüz bu arada başka bir parça başlattı
                    sh.plan = None;
                }
            }
        }

        // --- kullanıcı bakmıyorken yeni parça başladıysa haber ver
        {
            let sh = shared.lock().unwrap();
            if st.active && !st.paused && st.gen == sh.gen && st.gen != told {
                told = st.gen;
                let away = !sh.focused || sh.ui_alive.elapsed() >= UI_STALE;
                if let Some(t) = sh.cur.and_then(|c| sh.queue.get(c)).filter(|_| away && sh.notify) {
                    notifier.track(t);
                }
            }
        }

        // --- 2) bitişe yaklaşıldıysa sıradakini hazırla
        let prep = {
            let mut sh = shared.lock().unwrap();
            // tek parça tekrarında geçiş yapılmaz: aynı parça boşluksuz döner
            let auto = sh.auto_dj && !sh.repeat_one;
            let lead = sh.fade + if auto { DJ_LEAD } else { PREFETCH_LEAD };
            let near_end = match (st.total, sh.queue.get(sh.cur.unwrap_or(usize::MAX))) {
                (Some(total), _) => total.saturating_sub(st.pos) <= lead,
                (None, Some(t)) => Duration::from_millis(t.duration_ms()).saturating_sub(st.pos) <= lead,
                _ => false,
            };
            let ready =
                st.gen == sh.gen && st.active && sh.plan.is_none() && !sh.stop_after_track && near_end;
            match (ready, sh.cur) {
                (true, Some(cur)) => match pick(&sh, cur, true) {
                    Some(idx) => {
                        let plan = Plan {
                            base_gen: sh.gen,
                            next_gen: sh.gen + 1,
                            idx,
                            track_id: sh.queue[idx].id,
                        };
                        sh.plan = Some(plan);
                        Some((
                            plan,
                            sh.queue[idx].clone(),
                            (sh.fade, auto),
                            sh.cache_keep,
                            sh.normalize,
                        ))
                    }
                    None => None,
                },
                _ => None,
            }
        };
        if let Some((plan, track, (fade, auto), keep, normalize)) = prep {
            let (shared, sc, player) = (shared.clone(), sc.clone(), player.clone());
            let _ = std::thread::Builder::new()
                .name("prefetch".into())
                .spawn(move || {
                    let (progress, cancel) = (AtomicU32::new(0), AtomicBool::new(false));
                    match crate::cache::fetch_clip(&sc, &track, &progress, &cancel, keep, normalize) {
                        Ok(clip) => {
                            if shared.lock().unwrap().plan == Some(plan) {
                                player.queue_next(plan.base_gen, plan.next_gen, clip, fade, auto);
                            }
                        }
                        Err(_) => {
                            // hazırlanamadı: plan bırakılır, parça bitince normal yoldan geçilir
                            let mut sh = shared.lock().unwrap();
                            if sh.plan == Some(plan) {
                                sh.plan = None;
                            }
                        }
                    }
                });
        }

        // --- 3) arayüz uyurken parça bitti / "sonraki" istendi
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
            let Some(i) = pick(&sh, cur, ended) else {
                continue;
            };
            let track = sh.queue[i].clone();
            sh.gen += 1;
            sh.cur = Some(i);
            sh.plan = None;
            sh.advanced = true;
            (sh.gen, track, sh.cache_keep, sh.normalize)
        };
        let (gen, track, keep, normalize) = job;
        player.stop();
        let (progress, cancel) = (AtomicU32::new(0), AtomicBool::new(false));
        if let Ok(clip) = crate::cache::fetch_clip(&sc, &track, &progress, &cancel, keep, normalize) {
            // bu arada arayüz uyanıp başka bir parça başlattıysa eski işi bırak
            if shared.lock().unwrap().gen == gen {
                player.load(gen, clip);
            }
        }
    }
}
