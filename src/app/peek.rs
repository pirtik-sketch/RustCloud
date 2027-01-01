//! Rust, app/peek.rs, en güzel yerini dinle — `Alt` basılıyken bir şarkının üstünde durunca en vurucu 15 saniyesi çalar,
//! bırakınca kendi şarkın kaldığı yerden sürer. Bölümü highlight.rs bulur, müziği ses thread'i bekletir.

use super::widgets::{self, one_line};
use super::{App, Msg, View};
use crate::highlight::{self, Highlight};
use crate::icons::{self, Icon};
use crate::sc::{Res, Track};
use crate::settings::PeekMode;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Id, Key, Modifiers, Rect, Stroke};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Üstünde bu kadar durunca hazırlanır; Alt'sız kipte yanlışlıkla başlamasın diye daha uzun
const HOVER: Duration = Duration::from_millis(180);
const HOVER_ONLY: Duration = Duration::from_millis(800);
/// Kartlar arasındaki boşluktan geçerken müzik gidip gelmesin
const GRACE: Duration = Duration::from_millis(350);
/// Yeniden üstüne gelince beklemeden çalsın diye saklananlar
const KEPT: usize = 16;
const KEPT_BYTES: usize = 3 << 20;

#[derive(Default)]
pub(super) struct Peeks {
    /// bu karede dinletilebilir (Alt basılı, başka iş yok)
    armed: bool,
    /// bu karede imlecin altındaki parça
    under: Option<Track>,
    /// hangi parçanın üstünde ne zamandır durulduğu
    over: Option<(u64, Instant)>,
    /// imleç parçadan ne zaman ayrıldı
    left: Option<Instant>,
    /// tıklandı ya da başka bir tuşa basıldı: Alt bırakılana (imleç ayrılana) dek dinletme
    blocked: bool,
    now: Option<Now>,
    seq: u64,
    kept: VecDeque<Highlight>,
}

struct Now {
    track: Track,
    stage: Stage,
    cancel: Arc<AtomicBool>,
    /// menüden istendi: imlecin yeri ve Alt önemsiz
    pinned: bool,
}

enum Stage {
    Loading,
    Playing {
        /// bölümün başladığı saniye: verideki ve parçadaki yeri
        at: f64,
        song_at: f64,
        since: Instant,
    },
    /// 15 saniye doldu ya da duraklatıldı; değeri parçadaki yeri
    Done(f64),
    Failed(String),
}

impl App {
    /// Kare başında: parçaların üstüne gelinince dinletilecek mi
    pub(super) fn arm_peek(&mut self, ctx: &egui::Context) {
        let mode = self.settings.peek;
        let elsewhere = self.mini
            || self.karaoke.is_some()
            || matches!(self.page.view, View::Quiz | View::Swipe)
            || self.palette.is_some()
            || self.picker.is_some()
            || self.drag.is_some();
        let (alt, focused, busy) = ctx.input(|i| {
            let m = i.modifiers;
            let key = |e: &egui::Event| {
                matches!(e, egui::Event::Key { key, pressed: true, .. } if *key != Key::Enter)
            };
            (
                m.alt && !m.ctrl && !m.command, // AltGr, Ctrl+Alt sayılır
                i.viewport().focused.unwrap_or(true),
                i.pointer.any_pressed() || i.events.iter().any(key),
            )
        });
        let p = &mut self.peeks;
        if mode == PeekMode::Alt && !alt {
            p.blocked = false;
        } else if busy {
            p.blocked = true;
        }
        let wanted = match mode {
            PeekMode::Off => false,
            PeekMode::Alt => alt,
            PeekMode::Hover => true,
        };
        p.armed = wanted && focused && !elsewhere && !self.jam.active();
    }

    /// Satır ve kartlardan: imleç bunun üstündeyse dinletilecek parça bu
    pub(super) fn peek_source(&mut self, resp: &egui::Response, t: &Track) {
        if self.peeks.armed && resp.contains_pointer() {
            self.peeks.under = Some(t.clone());
        }
    }

    /// Kare sonunda: başlat, sürdür ya da bitir
    pub(super) fn tick_peek(&mut self, ctx: &egui::Context) {
        let under = self.peeks.under.take();
        if let Some(n) = &mut self.peeks.now {
            if let Stage::Playing { song_at, since, .. } = n.stage {
                if self.pstat.peek.is_none() && since.elapsed() > Duration::from_millis(500) {
                    n.stage = Stage::Done(song_at + highlight::LEN);
                }
            }
        }
        if self.peeks.now.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            self.keep_peek();
            return;
        }
        if let Some(n) = self.peeks.now.as_ref().filter(|n| n.pinned) {
            let over = matches!(n.stage, Stage::Done(_));
            if over || ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.stop_peek();
            }
            return;
        }
        if under.is_none() && self.settings.peek == PeekMode::Hover {
            self.peeks.blocked = false;
        }
        if !self.peeks.armed || self.peeks.blocked {
            self.peeks.over = None;
            self.stop_peek();
            return;
        }
        let Some(t) = under else {
            self.peeks.over = None;
            if self.peeks.now.is_some() {
                let left = *self.peeks.left.get_or_insert_with(Instant::now);
                match GRACE.checked_sub(left.elapsed()) {
                    Some(rest) => ctx.request_repaint_after(rest),
                    None => self.stop_peek(),
                }
            }
            return;
        };
        self.peeks.left = None;
        if self.peeks.now.as_ref().is_some_and(|n| n.track.id == t.id) {
            return;
        }
        let since = match self.peeks.over {
            Some((id, at)) if id == t.id => at,
            _ => {
                let now = Instant::now();
                self.peeks.over = Some((t.id, now));
                now
            }
        };
        let wait = if ctx.input(|i| i.modifiers.alt) {
            HOVER
        } else {
            HOVER_ONLY
        };
        match wait.checked_sub(since.elapsed()) {
            Some(rest) => ctx.request_repaint_after(rest),
            None => self.start_peek(t, false),
        }
    }

    /// Bölümü bul ve çal; hazır olana dek müzik (ya da önceki önizleme) sürer
    pub(super) fn start_peek(&mut self, t: Track, pinned: bool) {
        if pinned && self.jam.active() {
            self.notify(
                t!(
                    "Birlikte dinlerken önizleme kapalı",
                    "Previews are off while listening together"
                ),
                false,
            );
            return;
        }
        if let Some(old) = self.peeks.now.take() {
            old.cancel.store(true, Relaxed);
        }
        let t = self.stand_in(&t).clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.peeks.seq += 1;
        self.peeks.left = None;
        self.peeks.now = Some(Now {
            track: t.clone(),
            stage: Stage::Loading,
            cancel: cancel.clone(),
            pinned,
        });
        if let Some(h) = self.peeks.kept.iter().find(|h| h.clip.id == t.id).cloned() {
            self.play_peek(h);
            return;
        }
        if !t.is_playable() {
            let why = t.note().unwrap_or(t!("çalınamaz", "not playable"));
            self.peek_failed(why.to_owned());
            return;
        }
        let (sc, seq, normalize) = (self.sc.clone(), self.peeks.seq, self.settings.normalize);
        self.spawn(move || Msg::Peek {
            seq,
            res: highlight::fetch(&sc, &t, None, highlight::LEN, normalize, &cancel).map(Box::new),
        });
    }

    pub(super) fn peek_ready(&mut self, seq: u64, res: Res<Box<Highlight>>) {
        if seq != self.peeks.seq || self.peeks.now.is_none() {
            return;
        }
        match res {
            Ok(h) => self.play_peek(*h),
            Err(e) => self.peek_failed(e),
        }
    }

    fn peek_failed(&mut self, why: String) {
        if let Some(n) = &mut self.peeks.now {
            n.stage = Stage::Failed(why);
        }
        self.player.peek_stop(); // bir önceki parçanınki sürüyor olabilir
    }

    fn play_peek(&mut self, h: Highlight) {
        let Some(n) = &mut self.peeks.now else { return };
        n.stage = Stage::Playing {
            at: h.at,
            song_at: h.song_at,
            since: Instant::now(),
        };
        self.player
            .peek(h.clip.clone(), h.at, highlight::LEN, h.gain.unwrap_or(1.0));
        let kept = &mut self.peeks.kept;
        kept.retain(|k| k.clip.id != h.clip.id);
        if h.clip.data.len() < KEPT_BYTES {
            kept.push_front(h);
            kept.truncate(KEPT);
        }
    }

    pub(super) fn stop_peek(&mut self) {
        self.peeks.left = None;
        if let Some(n) = self.peeks.now.take() {
            n.cancel.store(true, Relaxed);
            self.player.peek_stop();
        }
    }

    /// Asıl parça başlıyor: önizlemeyi ses thread'i kendisi bırakır
    pub(super) fn drop_peek(&mut self) {
        if let Some(n) = self.peeks.now.take() {
            n.cancel.store(true, Relaxed);
        }
        self.peeks.blocked = true;
    }

    /// Enter: şarkıyı önizlemenin olduğu yerden çal; sıra olduğu gibi kalır
    fn keep_peek(&mut self) {
        let Some(n) = &self.peeks.now else { return };
        let sec = match n.stage {
            Stage::Playing { at, song_at, .. } => {
                let pos = self.pstat.peek.map_or(at, |p| p.1);
                song_at + (pos - at).max(0.0)
            }
            Stage::Done(at) => at,
            _ => return,
        };
        let (t, ms) = (n.track.clone(), (sec * 1000.0) as u64);
        if self.current_id() == Some(t.id) {
            self.stop_peek();
            self.peeks.blocked = true;
            self.play_from(t, ms);
            return;
        }
        let at = self.cur.map_or(0, |c| c + 1).min(self.queue.len());
        let id = t.id;
        Arc::make_mut(&mut self.queue).insert(at, t);
        self.start(at);
        self.resume_pos = Some((id, ms));
    }

    /// İmlecin yanındaki küçük kart
    pub(super) fn peek_view(&mut self, ctx: &egui::Context) {
        let Some(n) = &self.peeks.now else { return };
        let Some(at) = ctx.input(|i| i.pointer.latest_pos()) else {
            return;
        };
        let p = theme::p();
        let from_here = t!("Enter: buradan çal", "Enter: play from here");
        let mut done = None;
        let sub = match &n.stage {
            Stage::Loading => t!("En güzel yeri aranıyor…", "Finding the best part…").to_owned(),
            Stage::Playing { at, song_at, .. } => {
                let pos = self.pstat.peek.map_or(*at, |p| p.1);
                done = Some(((pos - at) / highlight::LEN).clamp(0.0, 1.0) as f32);
                format!("{}  ·  {from_here}", fmt_time((song_at * 1000.0) as u64))
            }
            Stage::Done(_) => {
                done = Some(1.0);
                from_here.to_owned()
            }
            Stage::Failed(e) => tf!("Dinletilemedi: {}", "No preview: {}", e),
        };
        let loading = matches!(n.stage, Stage::Loading);
        let t = n.track.clone();
        let size = vec2(272.0, 60.0);
        let screen = ctx.screen_rect().shrink(8.0);
        // imlecin üstünde: altta ipuçları açılır
        let y = if at.y - size.y - 16.0 < screen.top() {
            at.y + 28.0
        } else {
            at.y - size.y - 16.0
        };
        let min = pos2(
            (at.x + 14.0).min(screen.right() - size.x).max(screen.left()),
            y.min(screen.bottom() - size.y),
        );
        let r = Rect::from_min_size(min, size);
        egui::Area::new(Id::new("peek"))
            .fixed_pos(min)
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                let painter = ui.painter().clone();
                painter.add(widgets::popup_frame().paint(r));
                let cover = Rect::from_min_size(r.min + vec2(9.0, 9.0), vec2(38.0, 38.0));
                let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
                widgets::art(ui, cover, tex, t.id, 0.0, false);
                let w = r.right() - cover.right() - 22.0;
                let x = cover.right() + 11.0;
                let g = one_line(ui, t.title(), theme::bold(13.0), p.text, w);
                painter.galley(pos2(x, r.top() + 11.0), g, p.text);
                let g = one_line(ui, &sub, theme::regular(12.0), p.secondary, w);
                painter.galley(pos2(x, r.top() + 29.0), g, p.secondary);
                if loading {
                    painter.rect_filled(cover, theme::r(2.0, 6.0), egui::Color32::from_black_alpha(120));
                    let turn = ctx.input(|i| i.time) as f32 * 5.0;
                    let arc = (0..=20)
                        .map(|k| cover.center() + 9.0 * egui::Vec2::angled(turn + k as f32 * 0.22))
                        .collect();
                    let line = Stroke::new(2.0_f32, egui::Color32::WHITE);
                    painter.add(egui::Shape::line(arc, line));
                } else {
                    let small = Rect::from_center_size(cover.center(), vec2(15.0, 15.0));
                    painter.rect_filled(cover, theme::r(2.0, 6.0), egui::Color32::from_black_alpha(90));
                    icons::paint(&painter, Icon::Headphones, small, egui::Color32::WHITE);
                }
                if let Some(f) = done {
                    let line = Rect::from_min_size(pos2(x, r.bottom() - 9.0), vec2(w, 3.0));
                    painter.rect_filled(line, 1.5, p.surface_hi);
                    let full = Rect::from_min_size(line.min, vec2(w * f, 3.0));
                    painter.rect_filled(full, 1.5, p.accent);
                }
            });
        ctx.request_repaint_after(Duration::from_millis(33));
    }
}
