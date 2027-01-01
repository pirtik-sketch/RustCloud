//! Rust, focus.rs, odak zamanlayıcısı — çalışma ve mola turları. Kendi thread'inde sayar: pencere gizliyken de turu
//! değiştirir, çanı çalar, istenirse molada müziği durdurur. Çalışılan dakikalar günlere göre focus.json'da.

use crate::alarm::Tune;
use crate::notify::Notifier;
use crate::player::Player;
use crate::stats::local_now;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Süreler dakika
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub work: u32,
    pub rest: u32,
    pub rounds: u32,
    /// molada müzik dursun
    pub hush: bool,
    pub bell: bool,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            work: 25,
            rest: 5,
            rounds: 4,
            hush: false,
            bell: true,
        }
    }
}

impl Plan {
    pub fn sanitize(&mut self) {
        self.work = self.work.clamp(1, 180);
        self.rest = self.rest.clamp(1, 60);
        self.rounds = self.rounds.clamp(1, 12);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Work,
    Rest,
}

#[derive(Clone, Copy, Debug)]
enum Left {
    Until(Instant),
    Paused(Duration),
}

#[derive(Clone, Debug)]
pub struct Clock {
    pub plan: Plan,
    pub phase: Phase,
    /// 1'den başlar
    pub round: u32,
    left: Left,
}

/// Tur değişince ne oldu
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Turn {
    Rest,
    Work,
    Done,
}

impl Clock {
    pub fn new(plan: Plan, now: Instant) -> Self {
        let mut c = Self {
            plan,
            phase: Phase::Work,
            round: 1,
            left: Left::Paused(Duration::ZERO),
        };
        c.left = Left::Until(now + c.length());
        c
    }

    /// Şu anki turun bütün uzunluğu
    pub fn length(&self) -> Duration {
        let m = match self.phase {
            Phase::Work => self.plan.work,
            Phase::Rest => self.plan.rest,
        };
        Duration::from_secs(m as u64 * 60)
    }

    pub fn left(&self, now: Instant) -> Duration {
        match self.left {
            Left::Until(t) => t.saturating_duration_since(now),
            Left::Paused(d) => d,
        }
    }

    pub fn running(&self) -> bool {
        matches!(self.left, Left::Until(_))
    }

    pub fn toggle(&mut self, now: Instant) {
        self.left = match self.left {
            Left::Until(_) => Left::Paused(self.left(now)),
            Left::Paused(d) => Left::Until(now + d),
        };
    }

    /// Bu turda çalışılan dakikalar (molada 0)
    pub fn worked(&self, now: Instant) -> u32 {
        match self.phase {
            Phase::Work => ((self.length() - self.left(now)).as_secs() / 60) as u32,
            Phase::Rest => 0,
        }
    }

    /// Süre dolduysa sıradakine geç
    pub fn tick(&mut self, now: Instant) -> Option<Turn> {
        (self.running() && self.left(now).is_zero()).then(|| self.step(now))
    }

    /// Sıradaki tura geç; `Done` dönerse saat artık işe yaramaz
    pub fn step(&mut self, now: Instant) -> Turn {
        let turn = match self.phase {
            Phase::Work if self.round >= self.plan.rounds => return Turn::Done,
            Phase::Work => {
                self.phase = Phase::Rest;
                Turn::Rest
            }
            Phase::Rest => {
                self.phase = Phase::Work;
                self.round += 1;
                Turn::Work
            }
        };
        self.left = Left::Until(now + self.length());
        turn
    }
}

/// Günlere göre odaklanılan dakikalar
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Log(BTreeMap<i64, u32>);

impl Log {
    fn path() -> Option<std::path::PathBuf> {
        crate::session::config_dir().map(|d| d.join("focus.json"))
    }

    pub fn load() -> Self {
        let text = Self::path().and_then(|p| std::fs::read_to_string(p).ok());
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn add(&mut self, day: i64, mins: u32) {
        if mins == 0 {
            return;
        }
        *self.0.entry(day).or_default() += mins;
        // bir yıldan eskisi gerekmez
        self.0.retain(|d, _| *d > day - 370);
        if let (Some(p), Ok(text)) = (Self::path(), serde_json::to_string(self)) {
            let _ = p.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(p, text);
        }
    }

    pub fn of(&self, day: i64) -> u32 {
        self.0.get(&day).copied().unwrap_or(0)
    }

    /// Bugünle biten (ya da bugün henüz başlanmadıysa dünle biten) üst üste günler
    pub fn streak(&self, today: i64) -> u32 {
        let from = if self.of(today) > 0 { today } else { today - 1 };
        (0..).take_while(|k| self.of(from - k) > 0).count() as u32
    }
}

pub fn today() -> i64 {
    (local_now() as i64).div_euclid(86_400)
}

#[derive(Default)]
pub struct State {
    /// None: kurulu değil
    pub clock: Option<Clock>,
    pub log: Log,
    /// molada müziği biz durdurduk
    hushed: bool,
    /// birlikte dinlerken başkalarının müziğini durdurma
    pub shared: bool,
    /// hangi kuruluşun thread'i çalışıyor
    run: u64,
}

#[derive(Clone)]
pub struct Timer {
    pub state: Arc<Mutex<State>>,
    player: Player,
    notifier: Notifier,
}

impl Timer {
    pub fn new(player: Player, notifier: Notifier) -> Self {
        let state = State {
            log: Log::load(),
            ..State::default()
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            player,
            notifier,
        }
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn start(&self, plan: Plan, wake: impl Fn() + Send + 'static) {
        let run = self.with(|s| {
            s.clock = Some(Clock::new(plan, Instant::now()));
            s.hushed = false;
            s.run += 1;
            s.run
        });
        let me = self.clone();
        let _ = std::thread::Builder::new()
            .name("focus".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(200));
                let turn = me.with(|s| {
                    if s.run != run {
                        return Err(());
                    }
                    let c = s.clock.as_mut().ok_or(())?;
                    let plan = c.plan;
                    let full = (c.phase == Phase::Work).then_some(plan.work);
                    let turn = c.tick(Instant::now());
                    if let (Some(_), Some(m)) = (turn, full) {
                        s.log.add(today(), m);
                    }
                    Ok(turn.map(|t| (t, plan)))
                });
                match turn {
                    Err(()) => return,
                    Ok(None) => {}
                    Ok(Some((t, plan))) => {
                        me.turned(t, &plan, true);
                        wake();
                        if t == Turn::Done {
                            return;
                        }
                    }
                }
            });
    }

    /// Yeni turun gerektirdikleri; `by_clock`: süre doldu (kullanıcı atlamadı)
    fn turned(&self, t: Turn, plan: &Plan, by_clock: bool) {
        if plan.bell && by_clock {
            self.player.chime(match t {
                Turn::Rest => Tune::Rest,
                Turn::Work => Tune::Work,
                Turn::Done => Tune::Done,
            });
        }
        let st = self.player.status();
        let playing = st.active && !st.paused;
        let (stop, go) = self.with(|s| {
            let stop = t == Turn::Rest && plan.hush && playing && !s.shared;
            // art arda atlanınca durdurma daha işlenmemiş olabilir: durumuna bakmadan sürdür
            let go = t == Turn::Work && std::mem::take(&mut s.hushed);
            s.hushed |= stop;
            if t == Turn::Done {
                s.clock = None;
            }
            (stop, go)
        });
        if stop {
            self.player.pause();
        } else if go {
            self.player.play();
        }
        if by_clock {
            let (title, body) = match t {
                Turn::Rest => (
                    t!("Mola zamanı", "Time for a break"),
                    tf!("{} dakika dinlen", "Rest for {} minutes", plan.rest),
                ),
                Turn::Work => (
                    t!("Mola bitti", "Break's over"),
                    tf!("{} dakika odaklan", "Focus for {} minutes", plan.work),
                ),
                Turn::Done => (
                    t!("Eline sağlık, bitti!", "Well done, that's it!"),
                    tf!(
                        "{} tur, {} dakika odaklandın",
                        "{} rounds, {} minutes of focus",
                        plan.rounds,
                        plan.rounds * plan.work
                    ),
                ),
            };
            self.notifier.say("focus", title, &body);
        }
    }

    /// Sıradaki tura elle geç
    pub fn skip(&self) {
        let now = Instant::now();
        let turn = self.with(|s| {
            let c = s.clock.as_mut()?;
            let (mins, plan) = (c.worked(now), c.plan);
            let t = c.step(now);
            s.log.add(today(), mins);
            Some((t, plan))
        });
        if let Some((t, plan)) = turn {
            self.turned(t, &plan, false);
        }
    }

    pub fn toggle(&self) {
        self.with(|s| {
            if let Some(c) = &mut s.clock {
                c.toggle(Instant::now());
            }
        });
    }

    /// Bitir; çalışılan süre yine de yazılır
    pub fn stop(&self) {
        let back = self.with(|s| {
            s.run += 1;
            if let Some(c) = s.clock.take() {
                s.log.add(today(), c.worked(Instant::now()));
            }
            std::mem::take(&mut s.hushed)
        });
        if back {
            self.player.play();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, mins: u64) -> Instant {
        t0 + Duration::from_secs(mins * 60)
    }

    #[test]
    fn rounds_and_breaks_take_turns() {
        let t0 = Instant::now();
        let plan = Plan {
            work: 25,
            rest: 5,
            rounds: 2,
            ..Plan::default()
        };
        let mut c = Clock::new(plan, t0);
        assert_eq!(c.left(t0), Duration::from_secs(1500));
        assert_eq!(c.tick(at(t0, 24)), None);
        assert_eq!(c.worked(at(t0, 24)), 24);
        assert_eq!(c.tick(at(t0, 25)), Some(Turn::Rest));
        assert_eq!((c.phase, c.round, c.worked(at(t0, 27))), (Phase::Rest, 1, 0));
        assert_eq!(c.tick(at(t0, 30)), Some(Turn::Work));
        assert_eq!((c.phase, c.round), (Phase::Work, 2));
        assert_eq!(c.tick(at(t0, 54)), None);
        assert_eq!(c.tick(at(t0, 55)), Some(Turn::Done)); // son turdan sonra mola yok
    }

    #[test]
    fn a_paused_clock_waits() {
        let t0 = Instant::now();
        let mut c = Clock::new(Plan::default(), t0);
        c.toggle(at(t0, 10));
        assert!(!c.running());
        assert_eq!(c.tick(at(t0, 90)), None);
        assert_eq!(c.left(at(t0, 90)), Duration::from_secs(900));
        c.toggle(at(t0, 90));
        assert_eq!(c.tick(at(t0, 104)), None);
        assert_eq!(c.tick(at(t0, 105)), Some(Turn::Rest));
    }

    #[test]
    fn streak_of_days() {
        let mut l = Log::default();
        for d in [90, 97, 98, 99] {
            l.0.insert(d, 25);
        }
        assert_eq!((l.streak(99), l.streak(100), l.streak(101)), (3, 3, 0));
        l.0.insert(100, 5);
        assert_eq!(l.streak(100), 4);
    }

    #[test]
    fn odd_plans_are_fixed() {
        let mut p: Plan = serde_json::from_str(r#"{"work":0,"rounds":99}"#).unwrap();
        p.sanitize();
        assert_eq!((p.work, p.rest, p.rounds, p.bell), (1, 5, 12, true));
    }
}
