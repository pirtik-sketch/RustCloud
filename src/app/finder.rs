//! Rust, app/finder.rs, "Her yerden ara" — kısayola basınca ekranın üstünde açılan küçük arama kutusu. Yeni pencere açılmaz:
//! ana pencere küçülüp öne gelir, iş bitince eski hâline (tepsiye, simgeye ya da yerine) döner ve sıra, kısayola
//! basıldığında açık olan programa verilir.

use super::origin::Origin;
use super::widgets::{self, one_line};
use super::{App, Msg};
use crate::icons::{self, Icon};
use crate::lyrics::norm;
use crate::sc::{Res, Track};
use crate::theme;
use crate::util::fmt_time;
use crate::winext::{self, Was};
use eframe::egui::{
    self, pos2, vec2, Align2, Frame, Key, Modifiers, Pos2, Rect, Sense, Vec2, ViewportCommand, WindowLevel,
};
use std::collections::HashSet;
use std::time::{Duration, Instant};

const SIZE: Vec2 = vec2(640.0, 462.0);
/// Yazma bitince bu kadar sonra SoundCloud'a sorulur
const PAUSE: Duration = Duration::from_millis(260);
/// Görünen satır
const ROWS: usize = 6;
/// Kendi listelerinden en çok bu kadarı başta
const OWN: usize = 3;

/// Kutudan önce pencere ne hâldeydi
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Full,
    Mini(Option<Pos2>, Vec2),
    Pill,
}

pub(super) struct Finder {
    q: String,
    sel: usize,
    /// yazının son değiştiği an
    typed: Option<Instant>,
    seq: u64,
    busy: bool,
    /// (soru, yanıt)
    web: (String, Vec<Track>),
    own: Vec<Track>,
    shape: Shape,
    was: Was,
    /// pencere öne geldi (arkaya düşünce kapanacak)
    seen: bool,
    since: Instant,
    /// çizilen kare: kutu yerini alınca pencere görünür
    frames: u8,
}

impl App {
    /// Kısayol: kutu açıksa kapat
    pub(super) fn toggle_finder(&mut self, was: Was) {
        if self.finder.is_some() {
            return self.close_finder(true);
        }
        if self.waker.ringing() {
            return;
        }
        if self.idle.on.is_some() {
            self.close_scene();
        }
        let (at, size) = self.ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect.map(|r| r.min), v.inner_rect.map(|r| r.size()))
        });
        let shape = if self.pill.is_some() {
            Shape::Pill
        } else if self.mini {
            Shape::Mini(at, size.unwrap_or(vec2(420.0, 110.0)))
        } else {
            Shape::Full
        };
        self.palette = None;
        self.set_mini(true); // tam pencerenin boyunu ve yerini o saklar
        for c in [
            ViewportCommand::MaxInnerSize(Vec2::INFINITY),
            ViewportCommand::MinInnerSize(SIZE),
            ViewportCommand::InnerSize(SIZE),
            ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop),
            ViewportCommand::Focus,
        ] {
            self.ctx.send_viewport_cmd(c);
        }
        // oyun ya da tarayıcı hangi ekrandaysa orada, üst ortada
        let k = self.ctx.pixels_per_point().max(0.1);
        let area = winext::work_area(was.window).map(|a| a.map(|v| v as f32 / k));
        let area = match area {
            Some([l, t, r, b]) => Some(Rect::from_min_max(pos2(l, t), pos2(r, b))),
            None => self.screen_area(),
        };
        if let Some(a) = area {
            let at = pos2(a.center().x - SIZE.x / 2.0, a.top() + a.height() * 0.16);
            self.ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
        }
        self.finder = Some(Finder {
            q: String::new(),
            sel: 0,
            typed: None,
            seq: 0,
            busy: false,
            web: Default::default(),
            own: Vec::new(),
            shape,
            was,
            seen: false,
            since: Instant::now(),
            frames: 0,
        });
    }

    /// `back`: önceki programa dön
    pub(super) fn close_finder(&mut self, back: bool) {
        let Some(f) = self.finder.take() else { return };
        let top = match f.shape {
            Shape::Full => false,
            Shape::Mini(..) => self.settings.mini_on_top,
            Shape::Pill => true,
        };
        winext::sneak_out(f.was, self.desktop.window(), back, top);
        match f.shape {
            Shape::Full => {
                if let Some(at) = self.full_was.at {
                    self.ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
                }
                self.set_mini(false);
            }
            Shape::Pill => self.set_pill(true),
            Shape::Mini(at, size) => {
                let level = match self.settings.mini_on_top {
                    true => WindowLevel::AlwaysOnTop,
                    false => WindowLevel::Normal,
                };
                self.fit_mini();
                if !self.skin_on() {
                    self.ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
                }
                self.ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
                if let Some(at) = at {
                    self.ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
                }
            }
        }
    }

    pub(super) fn finder_found(&mut self, seq: u64, q: String, res: Res<Vec<Track>>) {
        let list = match res {
            Ok(v) => self.wanted(v),
            Err(_) => Vec::new(),
        };
        if let Some(f) = self.finder.as_mut().filter(|f| f.seq == seq) {
            f.busy = false;
            f.web = (q, list);
        }
    }

    /// Kendi beğenilerin, listelerin ve geçmişin içinde bütün sözcükleri geçenler
    fn find_own(&self, q: &str) -> Vec<Track> {
        let words: Vec<String> = norm(q)
            .split(' ')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut seen = HashSet::new();
        let fits = |t: &&Track| {
            let text = norm(&format!("{} {}", t.title(), t.artist()));
            words.iter().all(|w| text.contains(w.as_str()))
        };
        self.likes
            .iter()
            .chain(self.locals.iter().flat_map(|l| &l.tracks))
            .chain(&self.history)
            .filter(fits)
            .filter(|t| seen.insert(t.id))
            .take(OWN)
            .cloned()
            .collect()
    }

    fn is_url(q: &str) -> bool {
        q.contains("soundcloud.com/")
    }

    pub(super) fn finder_view(&mut self, ctx: &egui::Context) {
        let Some(mut f) = self.finder.take() else { return };
        // başka bir yere tıklanınca kendiliğinden kapanır
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        f.seen |= focused;
        f.frames = f.frames.saturating_add(1);
        match f.frames {
            4 => winext::cloak(self.desktop.window(), false),
            0..=3 => ctx.request_repaint(),
            _ => {}
        }
        let left = f.seen && !focused && f.since.elapsed() > Duration::from_millis(600);
        let q = f.q.trim().to_owned();
        // yazma durunca ara
        let ready = f.typed.is_some_and(|t| t.elapsed() >= PAUSE);
        if ready && q.chars().count() > 1 && !Self::is_url(&q) {
            f.typed = None;
            f.busy = true;
            f.seq += 1;
            let (sc, seq) = (self.sc.clone(), f.seq);
            let ask = q.clone();
            self.spawn(move || Msg::Finder(seq, ask.clone(), sc.search(&ask, 0)));
        } else if f.typed.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        // satırlar: yazı yokken son çalınanlar
        let list: Vec<(Track, bool)> = if q.is_empty() {
            self.history
                .iter()
                .take(ROWS)
                .map(|t| (t.clone(), false))
                .collect()
        } else {
            let mine: HashSet<u64> = f.own.iter().map(|t| t.id).collect();
            let web = f
                .web
                .1
                .iter()
                .filter(|t| !mine.contains(&t.id) && !f.web.0.is_empty());
            f.own
                .iter()
                .map(|t| (t.clone(), true))
                .chain(web.map(|t| (t.clone(), false)))
                .take(ROWS)
                .collect()
        };
        let url = Self::is_url(&q);
        let n = if url { 1 } else { list.len() };
        let act = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if act(Modifiers::NONE, Key::ArrowDown) {
            f.sel += 1;
        }
        if act(Modifiers::NONE, Key::ArrowUp) {
            f.sel = f.sel.saturating_sub(1);
        }
        f.sel = f.sel.min(n.saturating_sub(1));
        let add = act(Modifiers::SHIFT, Key::Enter);
        let soon = act(Modifiers::COMMAND, Key::Enter);
        let mut play = act(Modifiers::NONE, Key::Enter);
        let close = act(Modifiers::NONE, Key::Escape);
        let mut clicked = None;
        let p = theme::p();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(theme::film(p.bg, if p.dark { 110 } else { 170 })))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                let bar = Rect::from_min_size(r.min + vec2(14.0, 14.0), vec2(r.width() - 28.0, 56.0));
                ui.painter().rect_filled(bar, theme::r(6.0, 18.0), p.surface);
                let at = Rect::from_center_size(pos2(bar.left() + 28.0, bar.center().y), vec2(20.0, 20.0));
                icons::paint(ui.painter(), Icon::Search, at, p.secondary);
                let edit = Rect::from_min_max(
                    pos2(bar.left() + 52.0, bar.top() + 8.0),
                    pos2(bar.right() - 46.0, bar.bottom() - 8.0),
                );
                let before = f.q.clone();
                let hint = t!("Şarkı, sanatçı ya da bağlantı", "Song, artist or a link");
                let e = ui.put(
                    edit,
                    egui::TextEdit::singleline(&mut f.q)
                        .font(theme::regular(20.0))
                        .frame(false)
                        .vertical_align(egui::Align::Center)
                        .hint_text(hint),
                );
                e.request_focus();
                if f.q != before {
                    f.typed = Some(Instant::now());
                    f.sel = 0;
                    f.own = self.find_own(&f.q);
                    if f.q.trim().is_empty() {
                        f.web = Default::default();
                        f.busy = false;
                        f.seq += 1;
                    }
                    ctx.request_repaint_after(PAUSE);
                }
                if f.busy {
                    let at =
                        Rect::from_center_size(pos2(bar.right() - 24.0, bar.center().y), vec2(20.0, 20.0));
                    ui.put(at, egui::Spinner::new().size(18.0));
                }
                let mut y = bar.bottom() + 10.0;
                if url {
                    let row = Rect::from_min_size(pos2(r.left() + 14.0, y), vec2(r.width() - 28.0, 50.0));
                    ui.painter()
                        .rect_filled(row, theme::r(4.0, 12.0), theme::fade(p.accent, 0.22));
                    let at =
                        Rect::from_center_size(pos2(row.left() + 27.0, row.center().y), vec2(16.0, 16.0));
                    icons::paint(ui.painter(), Icon::Link, at, p.accent);
                    let text = t!("Bu bağlantıyı aç ve çal", "Open this link and play it");
                    ui.painter().text(
                        pos2(row.left() + 54.0, row.center().y),
                        Align2::LEFT_CENTER,
                        text,
                        theme::bold(14.0),
                        p.text,
                    );
                    let hit = ui.interact(row, ui.id().with("finder_url"), Sense::click());
                    play |= hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                } else if list.is_empty() {
                    let text = match (q.is_empty(), f.busy || f.typed.is_some()) {
                        (true, _) => t!("Ne dinlemek istersin?", "What would you like to hear?"),
                        (_, true) => "",
                        _ => t!(
                            "Bulamadım, başka bir şey dene",
                            "Nothing found, try something else"
                        ),
                    };
                    ui.painter().text(
                        pos2(r.center().x, y + 120.0),
                        Align2::CENTER_CENTER,
                        text,
                        theme::regular(15.0),
                        p.secondary,
                    );
                }
                if !url {
                    for (i, (t, mine)) in list.iter().enumerate() {
                        let row = Rect::from_min_size(pos2(r.left() + 14.0, y), vec2(r.width() - 28.0, 50.0));
                        y += 52.0;
                        if self.finder_row(ui, row, t, *mine, i == f.sel) {
                            clicked = Some(i);
                        }
                        if ui.rect_contains_pointer(row) && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                            f.sel = i;
                        }
                    }
                }
                self.finder_foot(ui, r, n > 0);
            });
        if let Some(i) = clicked {
            f.sel = i;
            play = true;
        }
        let pick = list.get(f.sel).map(|x| x.0.clone());
        self.finder = Some(f);
        if url && play {
            self.close_finder(true);
            self.open_from_outside(vec![q]);
        } else if let Some(t) = pick.filter(|_| play || add || soon) {
            if add {
                self.add_to_queue(t);
            } else if soon {
                self.play_next_track(t);
            } else {
                self.close_finder(true);
                let from = Origin::named(t!("Hızlı arama", "Quick search"));
                if self.current_id() != Some(t.id) || !self.is_playing() {
                    self.play_list_from(vec![t], 0, Some(from));
                }
            }
        } else if close || left {
            self.close_finder(close);
        }
    }

    /// Bir sonuç; tıklandıysa true
    fn finder_row(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track, mine: bool, sel: bool) -> bool {
        let p = theme::p();
        let resp = ui
            .interact(r, ui.id().with(("finder", t.id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if sel {
            ui.painter()
                .rect_filled(r, theme::r(4.0, 12.0), theme::fade(p.accent, 0.22));
        }
        let art = Rect::from_min_size(r.min + vec2(7.0, 6.0), vec2(38.0, 38.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 2.0, false);
        let x = art.right() + 12.0;
        let w = r.right() - x - 92.0;
        let c = match (self.is_current(t), self.can_play(t)) {
            (true, _) => p.accent,
            (_, false) => p.faint,
            _ => p.text,
        };
        let g = one_line(ui, t.title(), theme::bold(14.0), c, w);
        ui.painter().galley(pos2(x, r.top() + 7.0), g, c);
        let g = one_line(ui, t.artist(), theme::regular(12.5), p.secondary, w);
        ui.painter().galley(pos2(x, r.top() + 27.0), g, p.secondary);
        ui.painter().text(
            pos2(r.right() - 12.0, r.center().y),
            Align2::RIGHT_CENTER,
            fmt_time(t.duration_ms()),
            theme::regular(12.5),
            p.secondary,
        );
        if mine {
            let icon = if self.is_liked(t.id) {
                Icon::Heart
            } else {
                Icon::Library
            };
            let at = Rect::from_center_size(pos2(r.right() - 66.0, r.center().y), vec2(12.0, 12.0));
            icons::paint(ui.painter(), icon, at, p.accent);
        }
        resp.clicked()
    }

    /// Altta: çalan, düğmeleri ve tuşlar
    fn finder_foot(&mut self, ui: &mut egui::Ui, r: Rect, any: bool) {
        let p = theme::p();
        let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - 50.0), r.max);
        ui.painter().rect_filled(foot, 0.0, theme::film(p.bar, 200));
        ui.painter()
            .hline(foot.x_range(), foot.top(), egui::Stroke::new(1.0_f32, p.outline));
        // bildirim varsa tuşların yerinde o yazar
        let text = match &self.notice {
            Some(n) => n.msg.clone(),
            None if any => t!(
                "Enter: çal  ·  Shift+Enter: sıraya  ·  Ctrl+Enter: sıradaki  ·  Esc",
                "Enter: play  ·  Shift+Enter: queue  ·  Ctrl+Enter: next  ·  Esc"
            )
            .to_owned(),
            None => String::new(),
        };
        let c = if self.notice.is_some() { p.accent } else { p.faint };
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("finder_foot")
                .max_rect(foot.shrink2(vec2(14.0, 6.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let inner = &mut child;
        inner.spacing_mut().item_spacing.x = 4.0;
        if let Some(t) = self.current().cloned() {
            let (art, _) = inner.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(inner, art, tex, t.id, 2.0, false);
            let play = if self.is_playing() {
                Icon::Pause
            } else {
                Icon::Play
            };
            if icons::button(inner, play, 32.0, false).clicked() {
                self.toggle();
            }
            if icons::button(inner, Icon::Next, 30.0, false).clicked() {
                self.next(false);
            }
        }
        let x = inner.cursor().left() + 8.0;
        let g = one_line(ui, &text, theme::regular(12.0), c, foot.right() - 16.0 - x);
        let at = pos2(
            foot.right() - 16.0 - g.size().x,
            foot.center().y - g.size().y / 2.0,
        );
        ui.painter().galley(at, g, c);
    }
}
