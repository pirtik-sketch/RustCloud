//! Rust, continuer.rs, arka plan iş parçacığı:
//! 1) çalan parça bitmeden ~30 sn önce sıradakini indirip ses thread'ine hazırlar (boşluksuz/geçişli çalma),
//!    ses thread'i geçince yeni parçayı benimser;
//! 2) pencere gizliyken (tepsi) arayüz çalışmasa da parça bitince sıradakine geçer;
//! 3) kullanıcı başka pencereye bakarken parça değişince bildirim ister.

use crate::alarm::{self, Due};
use crate::gate;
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

/// Kısayol, medya tuşu ya da telefondan gelen istek: arayüz uyanıksa o yapar, uyuyorsa devam ettirici
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Go {
    Next,
    Prev,
    /// sıradaki bu parça; sıra bu arada değişmiş olabilir diye kimliğiyle
    Jump {
        at: usize,
        id: u64,
    },
}

/// Sırada arayüz dışından (telefon) yapılan değişiklik: buradaki sıraya hemen, arayüzünkine ilk karede uygulanır
#[derive(Clone)]
pub enum Edit {
    Insert {
        at: usize,
        tracks: Vec<Track>,
    },
    Remove {
        at: usize,
        id: u64,
    },
    Move {
        from: usize,
        to: usize,
        id: u64,
    },
    /// yepyeni sıra; çalan parça kalmaz
    Replace(Vec<Track>),
}

/// Parçanın sıradaki yeri: söylenen yerde değilse kimliğinden bulunur
pub fn find(queue: &[Track], at: usize, id: u64) -> Option<usize> {
    if queue.get(at).is_some_and(|t| t.id == id) {
        return Some(at);
    }
    queue.iter().position(|t| t.id == id)
}

impl Edit {
    pub fn apply(&self, queue: &mut Vec<Track>, cur: &mut Option<usize>) {
        match self {
            Edit::Insert { at, tracks } => {
                let at = (*at).min(queue.len());
                queue.splice(at..at, tracks.iter().cloned());
                if let Some(c) = cur.as_mut().filter(|c| at <= **c) {
                    *c += tracks.len();
                }
            }
            Edit::Remove { at, id } => {
                let Some(i) = find(queue, *at, *id).filter(|i| Some(*i) != *cur) else {
                    return;
                };
                queue.remove(i);
                if let Some(c) = cur.as_mut().filter(|c| i < **c) {
                    *c -= 1;
                }
            }
            Edit::Move { from, to, id } => {
                let Some(i) = find(queue, *from, *id) else {
                    return;
                };
                let t = queue.remove(i);
                let to = (*to).min(queue.len());
                queue.insert(to, t);
                if let Some(c) = cur {
                    *c = match *c {
                        c if c == i => to,
                        c if i < c && to >= c => c - 1,
                        c if i > c && to <= c => c + 1,
                        c => c,
                    };
                }
            }
            Edit::Replace(tracks) => {
                queue.clone_from(tracks);
                *cur = None;
            }
        }
    }
}

/// Sırayı değiştir; hazırlanan sıradaki artık geçersiz olabilir
pub fn edit(shared: &Mutex<Shared>, player: &Player, e: Edit) {
    let mut sh = shared.lock().unwrap();
    let mut cur = sh.cur;
    e.apply(Arc::make_mut(&mut sh.queue), &mut cur);
    sh.cur = cur;
    sh.edits.push(e);
    // boşluksuz eklenmiş hazırlık geri alınamaz: o parça yine de sıradaki olur
    if sh.plan.is_some() && !player.status().queued_locked {
        sh.plan = None;
        player.clear_queued();
    }
}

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
    /// bekleyen istekler: ilk uyanan (arayüz ya da burası) yapar
    pub go: Vec<Go>,
    /// arayüzün sırasına da uygulanacak değişiklikler
    pub edits: Vec<Edit>,
    /// birlikte dinlerken konuğuz: çalanı ev sahibi seçer
    pub locked: bool,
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
    /// uyurken müzik son bu kadar sürede yavaşça kısılır
    pub sleep_fade: Duration,
    /// müzik durunca ortam sesleri bu kadar daha sürer
    pub sleep_air: Duration,
    /// ortam seslerinin susacağı an (müzik burada durdurulduysa)
    pub air_until: Option<Instant>,
    /// müzik burada durduruldu; arayüz uyanınca haberi alır
    pub slept: bool,
    /// çalar saat; arayüz uyanmazsa burada çalar
    pub wake: Option<WakeJob>,
    /// çalar saat burada başladı; arayüz uyanınca devralır
    pub rang: Option<Instant>,
    /// gece yarısı yeni yıla girilince haber verilsin
    pub new_year: bool,
    /// kullanıcı şu an uygulamaya bakıyor
    pub focused: bool,
    /// kısayolla aralarında gezilecek ses çıkışları
    pub outputs: Vec<String>,
}

/// Kurulu çalar saat
#[derive(Clone)]
pub struct WakeJob {
    /// yerel saat, sn
    pub at: i64,
    pub tracks: Arc<Vec<Track>>,
    pub volume: f32,
    /// sesin yükselme süresi, sn
    pub ramp: f32,
}

/// Arayüz (ekran kilitliyken, pencere gizliyken) kendi başlamazsa çalar saati burası çalar
struct Ringing {
    /// vaktin geldiği an
    noticed: Instant,
    started: Option<Instant>,
}

/// Pencere bu sürede uyanmazsa beklemeden çal
const WAKE_WAIT: Duration = Duration::from_secs(5);

pub struct Continuer {
    pub shared: Arc<Mutex<Shared>>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            queue: Arc::new(Vec::new()),
            cur: None,
            gen: 0,
            repeat_all: false,
            repeat_one: false,
            stop_after_track: false,
            ui_alive: Instant::now(),
            go: Vec::new(),
            edits: Vec::new(),
            locked: false,
            advanced: false,
            plan: None,
            fade: Duration::ZERO,
            auto_dj: false,
            cache_keep: 0,
            normalize: false,
            notify: false,
            sleep_at: None,
            sleep_fade: Duration::ZERO,
            sleep_air: Duration::ZERO,
            air_until: None,
            slept: false,
            wake: None,
            rang: None,
            new_year: false,
            focused: true,
            outputs: Vec::new(),
        }
    }
}

impl Continuer {
    /// `wake`: pencereyi öne getirir
    pub fn new(sc: Arc<Sc>, player: Player, notifier: Notifier, wake: impl Fn() + Send + 'static) -> Self {
        let shared: Arc<Mutex<Shared>> = Arc::default();
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("continuer".into())
            .spawn(move || run(s, sc, player, notifier, wake));
        Self { shared }
    }
}

/// Çalar saatin listesini arayüz olmadan başlat: ilk çalınabilen parça, hiçbiri olmazsa çanlar
fn ring(shared: &Mutex<Shared>, sc: &Sc, player: &Player, job: &WakeJob) {
    player.stop();
    let v = job.volume * alarm::ramp(0.0, job.ramp);
    player.set_volume(v * v);
    let keep = {
        let mut sh = shared.lock().unwrap();
        sh.rang = Some(Instant::now());
        sh.queue = job.tracks.clone();
        sh.plan = None;
        sh.cache_keep
    };
    let (progress, cancel) = (AtomicU32::new(0), AtomicBool::new(false));
    for (i, t) in job.tracks.iter().enumerate().take(4) {
        if let Ok(clip) = crate::cache::fetch_clip(sc, t, &progress, &cancel, keep, false) {
            let mut sh = shared.lock().unwrap();
            // indirirken arayüz uyanıp kendisi başlattıysa ona bırak
            if sh.wake.as_ref().map(|w| w.at) != Some(job.at) {
                return;
            }
            sh.gen += 1;
            sh.cur = Some(i);
            sh.advanced = true;
            player.load(sh.gen, clip);
            return;
        }
    }
    if shared.lock().unwrap().wake.as_ref().map(|w| w.at) == Some(job.at) {
        player.set_bells(true);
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

/// Uyku zamanlayıcısı bitmeye `left` kala müziğin düzeyi
fn lull(left: Duration, fade: Duration) -> f32 {
    if fade.is_zero() || left >= fade {
        return 1.0;
    }
    // kulağa eşit adımlarla iner
    (left.as_secs_f32() / fade.as_secs_f32()).powf(1.7)
}

#[derive(Debug, PartialEq)]
enum Step {
    To(usize),
    Rewind,
}

/// Birikmiş istekler art arda uygulanınca varılan parça
fn follow(sh: &Shared, go: &[Go], pos: Duration) -> Option<Step> {
    let mut at = None;
    for g in go {
        let from = at.or(sh.cur);
        let to = match g {
            Go::Next => from.and_then(|c| pick(sh, c, false)),
            Go::Prev if at.is_none() && pos > Duration::from_secs(3) => return Some(Step::Rewind),
            Go::Prev => from.and_then(|c| (0..c).rev().find(|i| sh.queue[*i].is_playable())),
            Go::Jump { at, id } => find(&sh.queue, *at, *id),
        };
        at = to.or(at);
    }
    match at {
        Some(i) => Some(Step::To(i)),
        None if go.contains(&Go::Prev) => Some(Step::Rewind), // öncesi yok: başa sar
        None => None,
    }
}

fn run(
    shared: Arc<Mutex<Shared>>,
    sc: Arc<Sc>,
    player: Player,
    notifier: Notifier,
    wake: impl Fn() + Send + 'static,
) {
    let mut ringing: Option<Ringing> = None;
    // bildirimi gösterilmiş (ya da gerek görülmemiş) son parça
    let mut told = 0u64;
    let mut clock = local_now();
    // kısık düzey, müzik tamamen susana dek bırakılmaz
    let mut hold: Option<Instant> = None;
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let st = player.status();

        // --- uyku zamanlayıcısı: son dakikalarda kısılır; pencere gizliyken burada durdurulur
        let now = Instant::now();
        let (asleep, air) = {
            let mut sh = shared.lock().unwrap();
            if let Some(t) = sh.sleep_at {
                let left = t.saturating_duration_since(now);
                gate::dim(lull(left, sh.sleep_fade));
                hold = (left < Duration::from_secs(1)).then(|| now + Duration::from_millis(1200));
            } else if hold.map_or(true, |t| now >= t) {
                gate::dim(1.0);
            }
            let stale = sh.ui_alive.elapsed() >= UI_STALE;
            let due = stale && sh.sleep_at.is_some_and(|t| now >= t);
            if due {
                sh.sleep_at = None;
                sh.slept = true;
                sh.air_until = (!sh.sleep_air.is_zero()).then(|| now + sh.sleep_air);
            }
            let hush = stale && sh.air_until.is_some_and(|t| now >= t);
            (
                due,
                if due {
                    Some(sh.air_until.is_some())
                } else {
                    hush.then_some(false)
                },
            )
        };
        if asleep {
            player.pause();
        }
        if let Some(on) = air {
            player.air().set_mode(on, on);
        }

        // --- çalar saat
        let due = |w: &&WakeJob| alarm::due(w.at, local_now() as i64) == Due::Ring;
        let job = shared.lock().unwrap().wake.as_ref().filter(due).cloned();
        match job {
            None => ringing = None, // arayüz devraldı ya da vakti gelmedi
            Some(job) => {
                let r = ringing.get_or_insert_with(|| {
                    wake();
                    Ringing {
                        noticed: Instant::now(),
                        started: None,
                    }
                });
                let asleep = shared.lock().unwrap().ui_alive.elapsed() >= UI_STALE;
                if let Some(t) = r.started {
                    let v = job.volume * alarm::ramp(t.elapsed().as_secs_f32(), job.ramp);
                    player.set_volume(v * v);
                } else if asleep && r.noticed.elapsed() >= WAKE_WAIT {
                    r.started = Some(Instant::now());
                    ring(&shared, &sc, &player, &job);
                }
            }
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
            let mut go = std::mem::take(&mut sh.go);
            if sh.locked {
                go.clear();
            }
            if !ended && go.is_empty() {
                continue;
            }
            if ended && go.is_empty() && sh.stop_after_track {
                sh.stop_after_track = false;
                continue;
            }
            let i = if go.is_empty() {
                sh.cur.and_then(|c| pick(&sh, c, true))
            } else {
                match follow(&sh, &go, st.pos) {
                    Some(Step::To(i)) => Some(i),
                    Some(Step::Rewind) => {
                        player.seek(Duration::ZERO);
                        None
                    }
                    None => None,
                }
            };
            let Some(i) = i else { continue };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u64) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": format!("p{id}"), "duration": 200_000,
            "media": {"transcodings": [{
                "url": "https://x/s", "preset": "aac_160k",
                "format": {"protocol": "hls", "mime_type": "audio/mp4; codecs=\"mp4a.40.2\""}
            }]}
        }))
        .unwrap()
    }

    fn ids(q: &[Track]) -> Vec<u64> {
        q.iter().map(|t| t.id).collect()
    }

    #[test]
    fn edits_keep_the_playing_track() {
        let mut q: Vec<Track> = (1..=5).map(track).collect();
        let mut cur = Some(2); // 3
        let mut run = |e: Edit| {
            e.apply(&mut q, &mut cur);
            (ids(&q), cur)
        };
        let new = |id| vec![track(id)];
        assert_eq!(
            run(Edit::Insert {
                at: 3,
                tracks: new(9)
            }),
            (vec![1, 2, 3, 9, 4, 5], Some(2))
        );
        assert_eq!(
            run(Edit::Insert {
                at: 0,
                tracks: new(8)
            }),
            (vec![8, 1, 2, 3, 9, 4, 5], Some(3))
        );
        assert_eq!(
            run(Edit::Remove { at: 0, id: 8 }),
            (vec![1, 2, 3, 9, 4, 5], Some(2))
        );
        // yeri değişmiş parça kimliğinden bulunur; çalan parça çıkarılmaz
        assert_eq!(run(Edit::Remove { at: 0, id: 9 }), (vec![1, 2, 3, 4, 5], Some(2)));
        assert_eq!(run(Edit::Remove { at: 2, id: 3 }), (vec![1, 2, 3, 4, 5], Some(2)));
        assert_eq!(
            run(Edit::Move {
                from: 4,
                to: 0,
                id: 5
            }),
            (vec![5, 1, 2, 3, 4], Some(3))
        );
        assert_eq!(
            run(Edit::Move {
                from: 0,
                to: 4,
                id: 5
            }),
            (vec![1, 2, 3, 4, 5], Some(2))
        );
        assert_eq!(
            run(Edit::Move {
                from: 2,
                to: 0,
                id: 3
            }),
            (vec![3, 1, 2, 4, 5], Some(0))
        );
        assert_eq!(
            run(Edit::Insert {
                at: 99,
                tracks: new(7)
            })
            .0
            .last(),
            Some(&7)
        );
        assert_eq!(run(Edit::Replace(new(6))), (vec![6], None));
    }

    #[test]
    fn music_fades_before_sleep() {
        let s = Duration::from_secs;
        assert_eq!(lull(s(900), s(300)), 1.0);
        assert_eq!(lull(s(5), Duration::ZERO), 1.0);
        let v: Vec<f32> = (0..=300).rev().map(|t| lull(s(t), s(300))).collect();
        assert!(v.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.01));
        assert_eq!((v[0], v[300]), (1.0, 0.0));
    }

    #[test]
    fn requests_while_the_window_sleeps() {
        let mut sh = Shared::default();
        sh.queue = Arc::new((1..=4).map(track).collect());
        sh.cur = Some(1);
        let at = |sh: &Shared, go: &[Go], s| follow(sh, go, Duration::from_secs(s));
        assert_eq!(at(&sh, &[Go::Next], 50), Some(Step::To(2)));
        assert_eq!(at(&sh, &[Go::Next, Go::Next], 50), Some(Step::To(3)));
        assert_eq!(at(&sh, &[Go::Next, Go::Next, Go::Next], 50), Some(Step::To(3)));
        assert_eq!(at(&sh, &[Go::Prev], 50), Some(Step::Rewind));
        assert_eq!(at(&sh, &[Go::Prev], 1), Some(Step::To(0)));
        assert_eq!(at(&sh, &[Go::Next, Go::Prev], 50), Some(Step::To(1)));
        assert_eq!(at(&sh, &[Go::Jump { at: 0, id: 4 }], 0), Some(Step::To(3)));
        assert_eq!(at(&sh, &[Go::Jump { at: 0, id: 99 }], 0), None);
        sh.cur = Some(0);
        assert_eq!(at(&sh, &[Go::Prev], 1), Some(Step::Rewind));
        sh.cur = Some(3);
        assert_eq!(at(&sh, &[Go::Next], 1), None);
        sh.repeat_all = true;
        assert_eq!(at(&sh, &[Go::Next], 1), Some(Step::To(0)));
        // hiçbir şey çalmıyorken seçilen parça
        sh.cur = None;
        assert_eq!(at(&sh, &[Go::Jump { at: 2, id: 3 }], 0), Some(Step::To(2)));
    }
}
