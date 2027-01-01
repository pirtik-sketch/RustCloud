//! Rust, app/swipe.rs, kaydırarak keşfet — sana yakışan şarkıların en vurucu bölümü arka arkaya çalar; kart sağa
//! kaydırılınca beğenilir, sola kaydırılınca geçilir. Görülen şarkı bir daha çıkmaz.

use super::pages::Act;
use super::quiz::{askable, same_name, shuffled};
use super::suggest::blend;
use super::widgets::{self, one_line};
use super::{App, Msg, Page, View, QUICK_TAGS};
use crate::highlight::{self, Highlight};
use crate::icons::{self, Icon};
use crate::sc::{Res, Track};
use crate::theme;
use crate::util::{fmt_time, next_rand};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Modifiers, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// Sesi önceden hazırlanan kart sayısı
const AHEAD: usize = 3;
/// Havuz bunun altına inince yeni öneri istenir
const LOW: usize = 10;
const SEEDS: usize = 5;
/// Hatırlanan eski kartlar: bir daha çıkmasınlar
const SEEN_MAX: usize = 4000;
/// Geri alınabilen kart sayısı
const PAST_MAX: usize = 6;
/// Kart bu kadar çekilip bırakılırsa gider
const THROW: f32 = 110.0;
const FLIGHT: f32 = 0.32;
const GREEN: Color32 = Color32::from_rgb(48, 178, 92);
const RED: Color32 = Color32::from_rgb(214, 64, 58);

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Way {
    Like,
    Pass,
    /// bir daha önerilmesin
    Never,
}

struct Card {
    track: Track,
    clip: Option<Highlight>,
    asked: bool,
}

impl Card {
    fn new(track: Track) -> Self {
        Self {
            track,
            clip: None,
            asked: false,
        }
    }
}

/// Ekrandan uçup giden kart
struct Flight {
    track: Track,
    way: Way,
    from: f32,
    since: Instant,
}

#[derive(Default)]
pub(super) struct Swipe {
    here: bool,
    /// sayfaya girerken müzik çalıyordu: çıkınca sürsün
    resume: bool,
    /// ilki ekranda
    cards: VecDeque<Card>,
    pool: Vec<Track>,
    /// daha önce görülenler, eskiden yeniye; ilk girişte dosyadan okunur
    seen: Option<Vec<u64>>,
    /// benzerleri sorulmuş şarkılar
    asked: HashSet<u64>,
    busy: bool,
    /// üst üste boş dönen istekler ve sesi alınamayan kartlar
    dry: u8,
    /// ekrandaki kart çalmaya başladı
    playing: Option<Instant>,
    /// duraklatıldıysa bölümün kaçıncı saniyesinde
    paused: Option<f64>,
    /// bölüm sonuna dek çaldı, sıradakine geçilmedi
    ended: bool,
    pull: f32,
    flight: Option<Flight>,
    /// bu turda beğenilenler, yeniden eskiye
    liked: Vec<Track>,
    passed: usize,
    past: Vec<(Card, Way)>,
    /// kalp bu anda parladı
    beat: Option<Instant>,
}

fn path() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("seen.json"))
}

fn load_seen() -> Vec<u64> {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_seen(list: &[u64]) {
    let keep = &list[list.len().saturating_sub(SEEN_MAX)..];
    let (Some(p), Ok(body)) = (path(), serde_json::to_string(keep)) else {
        return;
    };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, body);
}

impl Swipe {
    fn top(&self) -> Option<&Card> {
        self.cards.front()
    }

    /// Ekrandaki kart değişti: ses ve çekme baştan
    fn reset_top(&mut self) {
        self.playing = None;
        self.paused = None;
        self.ended = false;
        self.pull = 0.0;
    }
}

impl App {
    pub(super) fn open_swipe(&mut self) {
        self.navigate(Page::simple(View::Swipe));
    }

    /// Yeni kartlar: beğenilerden, geçmişten ve listelerden birkaç şarkının benzerleri. Hiçbiri yoksa türlerden
    fn swipe_more(&mut self) {
        if self.swipe.busy {
            return;
        }
        let mut seeds: Vec<u64> = self
            .likes_head(300)
            .iter()
            .chain(&self.history)
            .chain(self.locals.iter().flat_map(|l| &l.tracks))
            .filter(|t| !self.is_blocked(t))
            .map(|t| t.id)
            .collect();
        seeds.sort_unstable();
        seeds.dedup();
        if seeds.iter().all(|id| self.swipe.asked.contains(id)) {
            self.swipe.asked.clear();
        }
        seeds.retain(|id| !self.swipe.asked.contains(id));
        let mut picked = Vec::new();
        while picked.len() < SEEDS && !seeds.is_empty() {
            let i = (next_rand(&mut self.rng) % seeds.len() as u64) as usize;
            picked.push(seeds.swap_remove(i));
        }
        self.swipe.asked.extend(&picked);
        self.swipe.busy = true;
        let sc = self.sc.clone();
        if picked.is_empty() {
            let n = QUICK_TAGS.len() as u64;
            let tags: Vec<&str> = (0..3)
                .map(|_| QUICK_TAGS[(next_rand(&mut self.rng) % n) as usize])
                .collect();
            self.spawn(move || {
                let of = |q: &&str| sc.search(q, 0).unwrap_or_default();
                Msg::SwipeMore(tags.iter().map(of).collect())
            });
            return;
        }
        self.spawn(move || {
            Msg::SwipeMore(std::thread::scope(|s| {
                let jobs: Vec<_> = picked.iter().map(|id| s.spawn(|| sc.related(*id))).collect();
                jobs.into_iter()
                    .filter_map(|j| j.join().ok()?.ok())
                    .collect::<Vec<_>>()
            }))
        });
    }

    pub(super) fn swipe_found(&mut self, lists: Vec<Vec<Track>>) {
        self.swipe.busy = false;
        let seen = self.swipe.seen.get_or_insert_with(load_seen);
        let mut have: HashSet<u64> = seen.iter().copied().collect();
        have.extend(self.history.iter().map(|t| t.id));
        have.extend(&self.in_lists);
        have.extend(self.swipe.pool.iter().map(|t| t.id));
        have.extend(self.swipe.cards.iter().map(|c| c.track.id));
        let names = self
            .swipe
            .pool
            .iter()
            .chain(self.swipe.cards.iter().map(|c| &c.track))
            .map(same_name)
            .collect();
        let found = blend(lists, &have, &names);
        let found: Vec<Track> = self
            .wanted(found)
            .into_iter()
            .filter(|t| !self.is_liked(t.id))
            .collect();
        // en yakışanlar önde, ama her seferinde aynı sırayla değil
        let mut fresh = askable(found);
        let rest = fresh.split_off(fresh.len().min(12));
        fresh = shuffled(fresh, &mut self.rng);
        fresh.extend(shuffled(rest, &mut self.rng));
        let s = &mut self.swipe;
        s.dry = if fresh.is_empty() { s.dry + 1 } else { 0 };
        s.pool.extend(fresh);
    }

    /// Kartları doldur, seslerini önceden hazırla
    fn swipe_fill(&mut self) {
        while self.swipe.cards.len() <= AHEAD && !self.swipe.pool.is_empty() {
            let t = self.swipe.pool.remove(0);
            self.swipe.cards.push_back(Card::new(t));
        }
        if self.swipe.pool.len() < LOW && self.swipe.dry < 4 {
            self.swipe_more();
        }
        let normalize = self.settings.normalize;
        let jobs: Vec<Track> = self
            .swipe
            .cards
            .iter_mut()
            .take(AHEAD)
            .filter(|c| !c.asked)
            .map(|c| {
                c.asked = true;
                c.track.clone()
            })
            .collect();
        for t in jobs {
            let sc = self.sc.clone();
            self.spawn(move || Msg::Swipe {
                id: t.id,
                res: highlight::fetch(&sc, &t, None, highlight::LEN, normalize, &AtomicBool::new(false))
                    .map(Box::new),
            });
        }
    }

    pub(super) fn swipe_ready(&mut self, id: u64, res: Res<Box<Highlight>>) {
        let s = &mut self.swipe;
        let Some(i) = s.cards.iter().position(|c| c.track.id == id) else {
            return;
        };
        match res {
            Ok(h) => {
                s.cards[i].clip = Some(*h);
                s.dry = 0;
            }
            // sesi alınamayan kart hiç gösterilmez
            Err(_) => {
                s.cards.remove(i);
                s.dry = s.dry.saturating_add(1);
                if i == 0 {
                    s.reset_top();
                }
            }
        }
    }

    /// Ekrandaki kartı çal; `at`: bölümün kaçıncı saniyesinden
    fn swipe_play(&mut self, at: f64) {
        let Some(h) = self.swipe.top().and_then(|c| c.clip.as_ref()) else {
            return;
        };
        let len = (highlight::LEN - at).max(0.5);
        self.player
            .peek(h.clip.clone(), h.at + at, len, h.gain.unwrap_or(1.0));
        self.swipe.playing = Some(Instant::now());
        self.swipe.paused = None;
        self.swipe.ended = false;
    }

    /// Bölümün kaçıncı saniyesi çalıyor
    fn swipe_pos(&self) -> Option<f64> {
        let c = self.swipe.top()?;
        let (id, pos) = self.pstat.peek?;
        (id == c.track.id).then(|| (pos - c.clip.as_ref().map_or(0.0, |h| h.at)).clamp(0.0, highlight::LEN))
    }

    fn swipe_toggle(&mut self) {
        match (self.swipe.paused, self.swipe_pos()) {
            (Some(at), _) => self.swipe_play(at),
            (None, Some(at)) => {
                self.player.peek_stop();
                self.swipe.paused = Some(at);
            }
            (None, None) => self.swipe_play(0.0),
        }
    }

    pub(super) fn swipe_go(&mut self, way: Way) {
        if self
            .swipe
            .flight
            .as_ref()
            .is_some_and(|f| f.since.elapsed() < Duration::from_millis(120))
        {
            return;
        }
        let Some(card) = self.swipe.cards.pop_front() else {
            return;
        };
        self.player.peek_stop();
        let t = card.track.clone();
        let from = self.swipe.pull;
        self.swipe.reset_top();
        self.swipe.flight = Some(Flight {
            track: t.clone(),
            way,
            from,
            since: Instant::now(),
        });
        match way {
            Way::Like => {
                if !self.is_liked(t.id) {
                    self.toggle_like(&t);
                    // her kartta bildirim çıkmasın: kalp parlıyor, kart sağdaki listeye giriyor
                    self.notice = None;
                }
                self.swipe.liked.insert(0, t.clone());
                self.swipe.beat = Some(Instant::now());
            }
            Way::Pass => self.swipe.passed += 1,
            Way::Never => {
                self.swipe.passed += 1;
                self.block(t.id, t.title());
            }
        }
        let s = &mut self.swipe;
        s.seen.get_or_insert_with(load_seen).push(t.id);
        s.past.push((card, way));
        if s.past.len() > PAST_MAX {
            s.past.remove(0);
        }
    }

    /// Son kartı geri getir; beğenildiyse beğeni de kalkar
    fn swipe_undo(&mut self) {
        let Some((card, way)) = self.swipe.past.pop() else {
            return;
        };
        self.player.peek_stop();
        let t = card.track.clone();
        match way {
            Way::Like => {
                self.swipe.liked.retain(|x| x.id != t.id);
                if self.like_ids.contains(&t.id) {
                    self.toggle_like(&t);
                    self.notice = None;
                }
            }
            Way::Pass => self.swipe.passed = self.swipe.passed.saturating_sub(1),
            Way::Never => {
                self.swipe.passed = self.swipe.passed.saturating_sub(1);
                self.unblock(t.id);
                self.notice = None;
            }
        }
        let s = &mut self.swipe;
        if let Some(seen) = &mut s.seen {
            seen.retain(|id| *id != t.id);
        }
        s.flight = None;
        s.reset_top();
        s.cards.push_front(card);
    }

    /// Her karede: sayfadan çıkınca bölüm susar, müzik kaldığı yerden sürer
    pub(super) fn tick_swipe(&mut self) {
        let here = self.page.view == View::Swipe
            && !self.now.open
            && !self.mini
            && self.karaoke.is_none()
            && !self.jam.active();
        if self.swipe.here && !here {
            if let Some(at) = self.swipe_pos() {
                self.swipe.paused = Some(at);
            }
            self.player.peek_stop();
            if let Some(seen) = &self.swipe.seen {
                save_seen(seen);
            }
            if std::mem::take(&mut self.swipe.resume) && self.pstat.active && self.pstat.paused {
                self.player.play();
            }
        }
        if here && !self.swipe.here {
            self.swipe.dry = 0;
            if self.pstat.active && !self.pstat.paused {
                self.swipe.resume = true;
                self.player.pause();
            }
        }
        self.swipe.here = here;
        if !here {
            return;
        }
        self.swipe_fill();
        // alttaki çubuktan müzik başlatıldıysa bölüm beklesin
        if self.is_playing()
            && self
                .swipe
                .playing
                .is_some_and(|t| t.elapsed() > Duration::from_secs(1))
        {
            if self.swipe.paused.is_none() {
                self.swipe.paused = Some(self.swipe_pos().unwrap_or(0.0));
                self.swipe.resume = false;
            }
            return;
        }
        let s = &self.swipe;
        let landed = s
            .flight
            .as_ref()
            .map_or(true, |f| f.since.elapsed().as_secs_f32() > FLIGHT * 0.6);
        let ready = s.top().is_some_and(|c| c.clip.is_some());
        match s.playing {
            None if ready && landed && s.paused.is_none() => self.swipe_play(0.0),
            // bölüm bitti
            Some(t) if s.paused.is_none() && !s.ended && t.elapsed() > Duration::from_millis(1500) => {
                if self.swipe_pos().is_none() {
                    if self.settings.swipe_auto && self.swipe.pull == 0.0 {
                        self.swipe_go(Way::Pass);
                    } else {
                        self.swipe.ended = true;
                    }
                }
            }
            _ => {}
        }
    }

    /// → beğen, ← geç, ↓ önerme, ↑ listeye ekle, Boşluk duraklat, Enter tamamını çal, Z geri al. Tuş bu sayfanınsa true
    pub(super) fn swipe_keys(&mut self, ctx: &egui::Context) -> bool {
        if !self.swipe.here {
            return false;
        }
        let act = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if act(Key::ArrowRight) {
            self.swipe_go(Way::Like);
        } else if act(Key::ArrowLeft) {
            self.swipe_go(Way::Pass);
        } else if act(Key::ArrowDown) {
            self.swipe_go(Way::Never);
        } else if act(Key::ArrowUp) {
            self.swipe_pick();
        } else if act(Key::Space) {
            self.swipe_toggle();
        } else if act(Key::Enter) {
            self.swipe_whole();
        } else if act(Key::Z) || act(Key::Backspace) {
            self.swipe_undo();
        } else {
            return false;
        }
        true
    }

    fn swipe_pick(&mut self) {
        if let Some(t) = self.swipe.top().map(|c| c.track.clone()) {
            self.open_picker(t);
        }
    }

    /// Tamamını, dinlenen yerden başlayarak çal
    fn swipe_whole(&mut self) {
        let Some(c) = self.swipe.top() else { return };
        let (t, from) = (c.track.clone(), c.clip.as_ref().map_or(0.0, |h| h.song_at));
        let at = self.swipe_pos().or(self.swipe.paused).unwrap_or(0.0);
        self.player.peek_stop();
        self.swipe.paused = Some(at);
        self.swipe.resume = false;
        self.play_from(t, ((from + at) * 1000.0) as u64);
    }

    // ---------- görünüm

    pub(super) fn swipe_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let sa = self.page_scroll("swipe");
        let out = sa.show(ui, |ui| {
            ui.add_space(20.0);
            let w = ui.available_width() - theme::SCROLL_GUTTER;
            let side = if w > 860.0 { 270.0 } else { 0.0 };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.vertical(|ui| {
                    ui.set_width(w - side);
                    self.swipe_head(ui);
                    self.swipe_stage(ui);
                });
                if side > 0.0 {
                    ui.vertical(|ui| {
                        ui.set_width(side);
                        self.swipe_side(ui, acts);
                    });
                }
            });
            if side == 0.0 {
                self.swipe_side(ui, acts);
            }
            ui.add_space(24.0);
        });
        self.page.scroll = out.state.offset.y;
    }

    fn swipe_head(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        widgets::hrow(ui, 34.0, |ui| {
            let title = t!("Kaydırarak keşfet", "Swipe to discover");
            ui.label(RichText::new(title).font(theme::bold(24.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.add_space(20.0);
                let mut auto = self.settings.swipe_auto;
                if widgets::toggle(ui, &mut auto).clicked() {
                    self.settings.swipe_auto = auto;
                    self.save_settings();
                }
                let text = t!("Kendiliğinden geç", "Move on by itself");
                ui.label(RichText::new(text).size(13.0).color(p.secondary))
                    .on_hover_text(t!(
                        "Bölüm bitince sıradaki karta geçer",
                        "Goes to the next card when the clip ends"
                    ));
            });
        });
        ui.add_space(4.0);
    }

    fn swipe_stage(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let w = ui.available_width();
        if self.jam.active() {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                let text = t!(
                    "Birlikte dinlerken keşfedilmez: müzik odadakilere de dururdu.",
                    "Discovering is off while listening together: it would pause everyone's music."
                );
                ui.label(RichText::new(text).color(p.secondary));
            });
            return;
        }
        let room = ui.ctx().screen_rect().height() - 48.0 - 72.0 - 336.0;
        let size = room.clamp(190.0, 380.0);
        let (area, _) = ui.allocate_exact_size(vec2(w, size + 34.0), Sense::hover());
        let home = Rect::from_center_size(area.center(), vec2(size, size));
        let id = ui.id().with("swipe_card");
        let Some(top) = self.swipe.top().map(|c| (c.track.clone(), c.clip.is_some())) else {
            self.swipe_empty(ui, home);
            self.swipe_flying(ui, home);
            return;
        };
        let (t, ready) = top;

        // sürükleme
        let resp = ui.interact(home, id, Sense::click_and_drag());
        if resp.dragged_by(egui::PointerButton::Primary) {
            self.swipe.pull += resp.drag_delta().x;
        }
        let released = resp.drag_stopped();
        let pull = self.swipe.pull;
        if released && pull.abs() > THROW {
            self.swipe_go(if pull > 0.0 { Way::Like } else { Way::Pass });
            ui.ctx().request_repaint();
            self.swipe_flying(ui, home);
            return;
        }
        if !resp.dragged() && pull != 0.0 {
            // bırakılınca yerine döner
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            let next = pull * (-14.0 * dt).exp();
            self.swipe.pull = if next.abs() < 0.5 { 0.0 } else { next };
            ui.ctx().request_repaint();
        }

        // alttaki kartlar, öndeki gittikçe öne gelir
        let leaving = self
            .swipe
            .flight
            .as_ref()
            .map_or(1.0, |f| (f.since.elapsed().as_secs_f32() / FLIGHT).min(1.0));
        let pulled = (pull.abs() / THROW).min(1.0);
        let next: Vec<Track> = self
            .swipe
            .cards
            .iter()
            .skip(1)
            .take(2)
            .map(|c| c.track.clone())
            .collect();
        for (k, nt) in next.iter().enumerate().rev() {
            let depth = (k as f32 + 2.0 - leaving - if k == 0 { pulled } else { 0.0 }).clamp(0.0, 2.4);
            self.swipe_art(ui, home, nt, depth, 0.0, 0.0);
        }
        self.swipe_art(ui, home, &t, 1.0 - leaving, pull, pull / 900.0);
        self.swipe_stamp(ui, home, pull);
        self.swipe_flying(ui, home);

        // duraklatıldıysa ya da bittiyse ortada oynat simgesi
        let hover = resp.hovered() && !resp.dragged();
        let still = self.swipe.paused.is_some() || self.swipe.ended;
        if ready && pull.abs() < 4.0 && (still || hover) {
            let c = home.center();
            ui.painter()
                .circle_filled(c, 32.0, Color32::from_black_alpha(150));
            let icon = if still { Icon::Play } else { Icon::Pause };
            let at = if still { vec2(3.0, 0.0) } else { Vec2::ZERO };
            icons::paint(
                ui.painter(),
                icon,
                Rect::from_center_size(c + at, vec2(24.0, 24.0)),
                Color32::WHITE,
            );
        }
        if resp.clicked() {
            self.swipe_toggle();
        }
        resp.on_hover_cursor(egui::CursorIcon::Grab);

        self.swipe_info(ui, &t, ready);
        self.swipe_buttons(ui, &t);
    }

    /// Öneri yokken ya da gelirken
    fn swipe_empty(&mut self, ui: &mut egui::Ui, home: Rect) {
        let p = theme::p();
        let dry = self.swipe.dry >= 4 && !self.swipe.busy;
        ui.painter()
            .rect_stroke(home, theme::r(6.0, 22.0), Stroke::new(1.5_f32, p.outline));
        if !dry {
            ui.put(
                Rect::from_center_size(home.center(), vec2(30.0, 30.0)),
                egui::Spinner::new(),
            );
            return;
        }
        ui.painter().text(
            home.center() - vec2(0.0, 34.0),
            Align2::CENTER_CENTER,
            t!("Öneriler alınamadı", "Couldn't get suggestions"),
            theme::bold(16.0),
            p.text,
        );
        let b = Rect::from_center_size(home.center() + vec2(0.0, 14.0), vec2(140.0, 36.0));
        let hit = ui
            .allocate_new_ui(egui::UiBuilder::new().max_rect(b), |ui| {
                ui.centered_and_justified(|ui| widgets::accent_button(ui, t!("Yeniden dene", "Try again")))
                    .inner
            })
            .inner;
        if hit.clicked() {
            self.swipe.dry = 0;
        }
    }

    /// Kartın resmi. `depth`: 0 önde, 1 bir arkada; `x`: yana kayma, `angle`: radyan
    fn swipe_art(&mut self, ui: &egui::Ui, home: Rect, t: &Track, depth: f32, x: f32, angle: f32) {
        let k = 1.0 - 0.07 * depth;
        let r = Rect::from_center_size(
            home.center() + vec2(x, 15.0 * depth + x.abs() * 0.04),
            home.size() * k,
        );
        let tex = t.art_url("t500x500").and_then(|u| self.art_tex(&u));
        let fade = (1.0 - 0.42 * depth).clamp(0.0, 1.0);
        let tint = match tex {
            Some(_) => theme::mix(theme::p().bg, Color32::WHITE, fade),
            None => theme::mix(theme::p().bg, widgets::placeholder(t.id), fade),
        };
        let rad = theme::r(6.0, 22.0);
        if depth < 0.5 {
            widgets::shadow(ui.painter(), r.shrink(6.0), rad, 26.0, 90);
        }
        let pivot = r.center_bottom() + vec2(0.0, r.height() * 0.6);
        widgets::tilted(ui.painter(), r, rad, tex, tint, pivot, angle);
    }

    /// Çekerken çıkan damga
    fn swipe_stamp(&self, ui: &egui::Ui, home: Rect, pull: f32) {
        let a = ((pull.abs() - 18.0) / 60.0).clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let right = pull > 0.0;
        let (text, c) = match right {
            true => (t!("BEĞEN", "LIKE"), GREEN),
            false => (t!("GEÇ", "SKIP"), RED),
        };
        let at = home.center_top() + vec2(pull, home.height() * 0.24);
        let g = ui
            .painter()
            .layout_no_wrap(text.to_owned(), theme::bold(30.0), Color32::WHITE);
        let r = Rect::from_center_size(at, g.size() + vec2(34.0, 16.0));
        ui.painter().rect_filled(r, 12.0, c.gamma_multiply(0.92 * a));
        ui.painter()
            .galley(r.center() - g.size() / 2.0, g, Color32::WHITE.gamma_multiply(a));
    }

    fn swipe_flying(&mut self, ui: &egui::Ui, home: Rect) {
        let Some(f) = &self.swipe.flight else { return };
        let k = f.since.elapsed().as_secs_f32() / FLIGHT;
        if k >= 1.0 {
            self.swipe.flight = None;
            return;
        }
        ui.ctx().request_repaint();
        let (t, way, from) = (f.track.clone(), f.way, f.from);
        let out = (ui.ctx().screen_rect().width() * 0.55).max(500.0);
        let e = k * k * 0.5 + k * 0.5;
        let fade = (1.0 - k).powf(0.7);
        let (x, y) = match way {
            Way::Like => (from + (out - from) * e, 0.0),
            Way::Pass => (from - (out + from) * e, 0.0),
            Way::Never => (from, 420.0 * e),
        };
        let r = Rect::from_center_size(home.center() + vec2(x, y), home.size());
        let tex = t.art_url("t500x500").and_then(|u| self.art_tex(&u));
        let base = match tex {
            Some(_) => Color32::WHITE,
            None => widgets::placeholder(t.id),
        };
        let pivot = r.center_bottom() + vec2(0.0, r.height() * 0.6);
        let angle = if way == Way::Never { 0.0 } else { x / 900.0 };
        widgets::tilted(
            ui.painter(),
            r,
            theme::r(6.0, 22.0),
            tex,
            base.gamma_multiply(fade),
            pivot,
            angle,
        );
    }

    fn swipe_info(&mut self, ui: &mut egui::Ui, t: &Track, ready: bool) {
        let p = theme::p();
        let w = ui.available_width();
        ui.add_space(8.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 78.0), Sense::hover());
        let tw = (w - 40.0).min(560.0);
        let center = |ui: &egui::Ui, text: &str, font, c, y: f32| {
            let g = one_line(ui, text, font, c, tw);
            let x = r.center().x - g.size().x / 2.0;
            ui.painter().galley(pos2(x, r.top() + y), g, c);
        };
        center(ui, t.title(), theme::bold(20.0), p.text, 0.0);
        center(ui, t.artist(), theme::regular(14.5), p.secondary, 28.0);
        // nerede olduğumuz
        let pos = self.swipe_pos().or(self.swipe.paused);
        let f = match (pos, self.swipe.ended) {
            (_, true) => 1.0,
            (Some(s), _) => (s / highlight::LEN).clamp(0.0, 1.0) as f32,
            _ => 0.0,
        };
        let line = Rect::from_center_size(pos2(r.center().x, r.top() + 61.0), vec2(260.0, 4.0));
        ui.painter().rect_filled(line, 2.0, p.surface_hi);
        if ready {
            let done = Rect::from_min_size(line.min, vec2(line.width() * f, line.height()));
            ui.painter().rect_filled(done, 2.0, p.accent);
        } else {
            // ses hazırlanırken gidip gelen ışık
            let k = (ui.input(|i| i.time) * 1.3).sin() as f32 * 0.5 + 0.5;
            let c = pos2(line.left() + k * (line.width() - 50.0), line.top());
            let glow = Rect::from_min_size(c, vec2(50.0, line.height()));
            ui.painter().rect_filled(glow, 2.0, p.faint);
        }
        if self.swipe.paused.is_none() && !self.swipe.ended {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        let from = self
            .swipe
            .top()
            .and_then(|c| c.clip.as_ref())
            .map(|h| fmt_time((h.song_at * 1000.0) as u64));
        if let Some(from) = from {
            let font = theme::regular(12.0);
            let y = line.center().y;
            ui.painter().text(
                pos2(line.left() - 10.0, y),
                Align2::RIGHT_CENTER,
                from,
                font.clone(),
                p.secondary,
            );
            let all = fmt_time(t.duration_ms());
            ui.painter().text(
                pos2(line.right() + 10.0, y),
                Align2::LEFT_CENTER,
                all,
                font,
                p.secondary,
            );
        }
    }

    fn swipe_buttons(&mut self, ui: &mut egui::Ui, t: &Track) {
        let p = theme::p();
        ui.add_space(6.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
        let beat = self.swipe.beat.map_or(1.0, |b| b.elapsed().as_secs_f32() / 0.35);
        if beat < 1.0 {
            ui.ctx().request_repaint();
        }
        let has = self.in_lists.contains(&t.id);
        let plus = if has { Icon::Check } else { Icon::Plus };
        let undo = !self.swipe.past.is_empty();
        let buttons = [
            (Icon::Undo, 22.0, -158.0, t!("Geri al (Z)", "Undo (Z)")),
            (Icon::Close, 31.0, -76.0, t!("Geç (←)", "Skip (←)")),
            (Icon::Heart, 31.0, 6.0, t!("Beğen (→)", "Like (→)")),
            (plus, 22.0, 78.0, t!("Listeye ekle (↑)", "Add to a playlist (↑)")),
            (
                Icon::Play,
                22.0,
                138.0,
                t!("Tamamını çal (Enter)", "Play the whole song (Enter)"),
            ),
        ];
        for (k, (icon, rad, x, tip)) in buttons.into_iter().enumerate() {
            let c = pos2(row.center().x + x + 10.0, row.center().y);
            let hit = Rect::from_center_size(c, Vec2::splat(rad * 2.0));
            let resp = ui
                .interact(hit, ui.id().with(("swipe_btn", k)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tip);
            let on = k != 0 || undo;
            let hov = resp.hovered() && on;
            let (fill, fg) = match k {
                2 => (
                    if hov {
                        theme::mix(p.accent, Color32::WHITE, 0.15)
                    } else {
                        p.accent
                    },
                    p.on_accent,
                ),
                _ if hov => (p.surface_hi, p.text),
                _ => (p.surface, if on { p.text } else { p.faint }),
            };
            let grow = if k == 2 && beat < 1.0 {
                (beat * std::f32::consts::PI).sin() * 6.0
            } else {
                0.0
            };
            ui.painter().circle_filled(c, rad + grow, fill);
            let d = rad * 0.82 + grow;
            let nudge = if icon == Icon::Play {
                vec2(1.5, 0.0)
            } else {
                Vec2::ZERO
            };
            icons::paint(
                ui.painter(),
                icon,
                Rect::from_center_size(c + nudge, Vec2::splat(d)),
                fg,
            );
            if !resp.clicked() || !on {
                continue;
            }
            match k {
                0 => self.swipe_undo(),
                1 => self.swipe_go(Way::Pass),
                2 => self.swipe_go(Way::Like),
                3 => self.swipe_pick(),
                _ => self.swipe_whole(),
            }
        }
        ui.vertical_centered(|ui| {
            let text = t!("Bunu bir daha önerme (↓)", "Don't suggest this again (↓)");
            let l = egui::Label::new(RichText::new(text).size(12.5).color(p.secondary)).sense(Sense::click());
            if ui
                .add(l)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.swipe_go(Way::Never);
            }
        });
    }

    /// Bu turda beğenilenler
    fn swipe_side(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let list = self.swipe.liked.clone();
        let n = list.len() + self.swipe.passed;
        widgets::hrow(ui, 34.0, |ui| {
            ui.label(
                RichText::new(t!("Bu turda beğendiklerin", "Liked this round"))
                    .font(theme::bold(14.0))
                    .color(p.text),
            );
        });
        let text = tf!("{} şarkıdan {}", "{1} of {0}", n, list.len());
        ui.label(RichText::new(text).size(12.5).color(p.secondary));
        ui.add_space(8.0);
        if list.is_empty() {
            let text = t!(
                "Beğendiklerin burada birikir. Hepsini tek tıkla listeye çevirebilirsin.",
                "Songs you like gather here. Turn them into a playlist with one click."
            );
            ui.add(egui::Label::new(RichText::new(text).size(13.0).color(p.faint)).wrap());
            return;
        }
        for (i, t) in list.iter().take(8).enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
            if ui.rect_contains_pointer(r) {
                ui.painter().rect_filled(r, theme::r(2.0, 8.0), p.surface);
            }
            let art = Rect::from_min_size(r.min + vec2(5.0, 5.0), vec2(36.0, 36.0));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, art, tex, t.id, 0.0, false);
            let (x, tw) = (art.right() + 10.0, r.right() - art.right() - 16.0);
            let g = one_line(ui, t.title(), theme::bold(13.0), p.text, tw);
            ui.painter().galley(pos2(x, r.top() + 6.0), g, p.text);
            let g = one_line(ui, t.artist(), theme::regular(12.0), p.secondary, tw);
            ui.painter().galley(pos2(x, r.top() + 24.0), g, p.secondary);
            resp.context_menu(|ui| self.track_menu(ui, t, None, acts));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.swipe.resume = false;
                acts.push(Act::PlayList(list.clone(), i));
            }
        }
        if list.len() > 8 {
            let text = tf!("ve {} şarkı daha", "and {} more", list.len() - 8);
            ui.label(RichText::new(text).size(12.5).color(p.secondary));
        }
        ui.add_space(10.0);
        if widgets::pill(ui, t!("Listeye çevir", "Make a playlist"), false).clicked() {
            acts.push(Act::NewLocal(list));
        }
    }
}
