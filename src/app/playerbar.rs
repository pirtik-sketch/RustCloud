//! Rust, app/playerbar.rs, soundcloud.com tarzı alt çubuk — solda kontroller, ortada süre + dalga formlu zaman çizgisi,
//! sağda çalan parça (kapak, başlık, kalp, "+") ve araçlar; en sağ altta ekolayzer düğmesi

use super::airpanel::air_icon;
use super::calm::CalmTab;
use super::eqpanel::SoundTab;
use super::header::CONTENT_MAX;
use super::now::NowTab;
use super::widgets::{self, one_line};
use super::{App, Repeat, Sleep};
use crate::icons::{self, Icon};
use crate::local::Artist;
use crate::settings::BarViz;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Frame, Layout, Rect, RichText, Sense, Stroke};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

/// Çubuğun yüksekliği (klasik görünümde SoundCloud'unki gibi ince)
pub(super) fn bar_h() -> f32 {
    theme::r(52.0, 76.0)
}

impl App {
    /// `a`: görünürlük ("şimdi çalıyor"da fare durunca kaybolur)
    pub(super) fn player_bar(&mut self, ctx: &egui::Context, a: f32) {
        if self.settings.tube {
            self.tube_bar(ctx, a);
            return;
        }
        let p = theme::p();
        egui::TopBottomPanel::bottom("player_bar")
            .exact_height(bar_h())
            .show_separator_line(false)
            .frame(Frame::none().fill(theme::fade(p.bar, a)))
            .show(ctx, |ui| {
                ui.multiply_opacity(a);
                let full = ui.max_rect();
                ui.painter()
                    .hline(full.x_range(), full.top() + 0.5, Stroke::new(1.0_f32, p.outline));
                let max_w = if p.classic { CONTENT_MAX } else { 1720.0 };
                let w = full.width().min(max_w);
                let r = Rect::from_center_size(full.center(), vec2(w - 36.0, full.height()));
                let wide = r.width() > 1180.0;
                let controls = Rect::from_min_size(r.min, vec2(theme::r(176.0, 204.0), r.height()));
                let tools_w = self.tools_width(wide);
                let info_w = (r.width() * 0.25).clamp(218.0, 380.0);
                let tools = Rect::from_min_max(pos2(r.right() - tools_w, r.top()), r.max);
                let info = Rect::from_min_max(
                    pos2(tools.left() - info_w, r.top()),
                    pos2(tools.left() - 6.0, r.bottom()),
                );
                let progress = Rect::from_min_max(
                    pos2(controls.right() + 8.0, r.top()),
                    pos2(info.left() - 16.0, r.bottom()),
                );
                self.bar_controls(ui, controls);
                self.timeline(ui, progress, "progress", theme::r(16.0, 38.0));
                self.flow_bubble(ctx, progress.shrink2(vec2(52.0, 0.0)));
                self.bar_info(ui, info, wide);
                self.bar_tools(ui, tools, wide);
            });
    }

    /// Sağdaki araçların toplam genişliği
    pub(super) fn tools_width(&self, wide: bool) -> f32 {
        let viz = self.settings.bar_viz != BarViz::Off && self.current().is_some();
        let extra = [
            (viz, 70.0),
            (self.sleep != Sleep::Off, 32.0),
            (self.focus_on(), 34.0),
            (self.air_now().is_some(), 32.0),
            (self.settings.alarm.on, 32.0),
        ];
        let base = if wide { 262.0 } else { 178.0 };
        base + extra.iter().filter(|x| x.0).map(|x| x.1).sum::<f32>()
    }

    pub(super) fn bar_controls(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 4.0;
        let ui = &mut child;
        // klasik görünümde SoundCloud sırası: önceki, oynat, sonraki, karıştır, tekrar
        if !p.classic {
            self.shuffle_button(ui, 30.0);
        }
        if icons::button(ui, Icon::Prev, 32.0, false)
            .on_hover_text(t!("Önceki (Ctrl+←)", "Previous (Ctrl+←)"))
            .clicked()
        {
            self.prev();
        }
        let play_icon = if self.is_playing() {
            Icon::Pause
        } else {
            Icon::Play
        };
        let play = if p.classic {
            icons::button_colored(ui, play_icon, 34.0, p.text, p.accent)
        } else {
            icons::round_button(ui, play_icon, 44.0, p.accent, p.on_accent)
        };
        if play
            .on_hover_text(t!("Oynat/duraklat (Boşluk)", "Play/pause (Space)"))
            .clicked()
        {
            self.toggle();
        }
        if icons::button(ui, Icon::Next, 32.0, false)
            .on_hover_text(t!("Sonraki (Ctrl+→)", "Next (Ctrl+→)"))
            .clicked()
        {
            self.next(false);
        }
        if p.classic {
            self.shuffle_button(ui, 30.0);
        }
        self.repeat_button(ui, 30.0);
    }

    pub(super) fn shuffle_button(&mut self, ui: &mut egui::Ui, size: f32) {
        let smart = self.shuffle && self.settings.smart_shuffle;
        let r = icons::button(ui, Icon::Shuffle, size, self.shuffle).on_hover_text(if smart {
            t!(
                "Akıllı karıştırma: araya benzer parçalar girer (sağ tık: seçenekler)",
                "Smart shuffle: similar tracks are mixed in (right-click: options)"
            )
        } else {
            t!(
                "Karıştır (Ctrl+S) · sağ tık: akıllı karıştırma",
                "Shuffle (Ctrl+S) · right-click: smart shuffle"
            )
        });
        if smart {
            icons::paint(
                ui.painter(),
                Icon::Sparkle,
                Rect::from_center_size(r.rect.right_top() + vec2(-6.0, 7.0), vec2(9.0, 9.0)),
                theme::p().accent,
            );
        }
        if r.clicked() {
            let on = !self.shuffle;
            self.set_shuffle(on);
        }
        r.context_menu(|ui| {
            let mut on = self.settings.smart_shuffle;
            if ui
                .checkbox(
                    &mut on,
                    t!(
                        "Akıllı karıştırma (benzer parçalar ekle)",
                        "Smart shuffle (mix in similar tracks)"
                    ),
                )
                .changed()
            {
                self.set_smart_shuffle(on);
                ui.close_menu();
            }
        });
    }

    pub(super) fn repeat_button(&mut self, ui: &mut egui::Ui, size: f32) {
        let icon = if self.repeat == Repeat::One {
            Icon::RepeatOne
        } else {
            Icon::Repeat
        };
        if icons::button(ui, icon, size, self.repeat != Repeat::Off)
            .on_hover_text(match self.repeat {
                Repeat::Off => t!("Tekrar kapalı (Ctrl+R)", "Repeat off (Ctrl+R)"),
                Repeat::All => t!("Sırayı tekrarla", "Repeat the queue"),
                Repeat::One => t!("Bu parçayı tekrarla", "Repeat this track"),
            })
            .clicked()
        {
            self.repeat = self.repeat.cycle();
            self.save_settings();
        }
    }

    /// Süre + zaman çizgisi: tıkla/sürükle sar, tekerlek ±5 sn, sağ tık A-B tekrar.
    /// Klasik görünümde ince çizgi, diğerlerinde parçanın dalga formu.
    pub(super) fn timeline(&mut self, ui: &mut egui::Ui, r: Rect, key: &str, h: f32) {
        let p = theme::p();
        let cy = r.center().y;
        let dur = self.current().map(|t| t.duration_ms()).unwrap_or(0);
        let pos = self.pos_ms();
        let bar = Rect::from_min_max(
            pos2(r.left() + 52.0, cy - h / 2.0),
            pos2(r.right() - 52.0, cy + h / 2.0),
        );
        if bar.width() < 20.0 {
            return;
        }
        let resp = ui
            .interact(bar, ui.id().with(key), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let mut f = if dur > 0 {
            (pos as f32 / dur as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pointer = resp
            .interact_pointer_pos()
            .or(resp.hover_pos())
            .map(|pp| ((pp.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
        let live = self.current().is_some();
        if let (Some(pf), true) = (pointer, live) {
            if resp.dragged_by(egui::PointerButton::Primary) {
                f = pf;
            }
            if resp.drag_stopped_by(egui::PointerButton::Primary) || resp.clicked() {
                self.seek_frac(pf);
                f = pf;
            }
        }
        if resp.hovered() && dur > 0 {
            let wheel = ui.input(|i| i.raw_scroll_delta.y);
            if wheel != 0.0 {
                self.seek_rel(5000 * wheel.signum() as i64);
            }
        }
        // süreler (sürüklerken bırakılacak yer)
        let shown = if resp.dragged() {
            (f * dur as f32) as u64
        } else {
            pos
        };
        ui.painter().text(
            pos2(r.left() + 40.0, cy),
            Align2::RIGHT_CENTER,
            fmt_time(shown),
            theme::regular(12.0),
            p.accent,
        );
        ui.painter().text(
            pos2(r.right() - 40.0, cy),
            Align2::LEFT_CENTER,
            fmt_time(dur),
            theme::regular(12.0),
            p.secondary,
        );
        let at = |v: f32| bar.left() + v * bar.width();
        let hover = pointer.filter(|_| resp.hovered() && !resp.dragged());
        let load = self
            .loading
            .then(|| self.load_progress.load(Relaxed) as f32 / 1000.0);
        let wave = self
            .wave
            .as_ref()
            .filter(|(id, _)| Some(*id) == self.current_id())
            .map(|(_, w)| w.clone());
        match wave {
            Some(w) if !p.classic => draw_wave(ui.painter(), bar, &w, f, hover, load),
            _ => {
                let t = theme::r(1.0, 2.0);
                let line = |a: f32, b: f32| Rect::from_min_max(pos2(at(a), cy - t), pos2(at(b), cy + t));
                ui.painter().rect_filled(line(0.0, 1.0), t, p.outline);
                if let Some(l) = load {
                    ui.painter().rect_filled(line(0.0, l), t, p.faint);
                }
                ui.painter().rect_filled(line(0.0, f), t, p.accent);
                if live {
                    let big = resp.hovered() || resp.dragged();
                    ui.painter()
                        .circle_filled(pos2(at(f), cy), if big { 5.0 } else { 3.5 }, p.accent);
                }
            }
        }
        // A-B işaretleri
        let ab = self.pstat.ab.filter(|_| self.pstat.gen == self.gen);
        let marks = match (ab, self.loop_a) {
            (Some((a, b)), _) => vec![(a.as_millis() as u64, "A"), (b.as_millis() as u64, "B")],
            (None, Some(a)) => vec![(a, "A")],
            _ => Vec::new(),
        };
        if let (Some((a, b)), true) = (ab, dur > 0) {
            let x = |d: Duration| at((d.as_millis() as f32 / dur as f32).clamp(0.0, 1.0));
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(x(a), bar.top()), pos2(x(b), bar.bottom())),
                2.0,
                theme::fade(p.accent, 0.2),
            );
        }
        for (ms, name) in marks {
            let x = at((ms as f32 / dur.max(1) as f32).clamp(0.0, 1.0));
            ui.painter().vline(
                x,
                (bar.top() - 3.0)..=(bar.bottom() + 3.0),
                Stroke::new(1.5_f32, p.text),
            );
            ui.painter().text(
                pos2(x + 3.0, bar.top() - 4.0),
                Align2::LEFT_CENTER,
                name,
                theme::bold(10.0),
                p.text,
            );
        }
        self.dj_mark(ui.painter(), bar, dur);
        self.timeline_marks(ui.painter(), bar, dur);
        if let Some(pf) = hover.filter(|_| dur > 0) {
            self.timeline_tip(ui.ctx(), bar, at(pf), (pf * dur as f32) as u64, dur);
        }
        if live {
            let key = egui::Id::new("loop_at");
            if resp.secondary_clicked() {
                let ms = pointer.map_or(pos, |f| (f * dur as f32) as u64);
                ui.data_mut(|d| d.insert_temp(key, ms));
            }
            let ms = ui.data(|d| d.get_temp(key)).unwrap_or(pos);
            resp.context_menu(|ui| self.loop_menu(ui, ms));
        }
    }

    /// Zaman çizgisinin sağ tık menüsü; `ms` sağ tıklanan an
    pub(super) fn loop_menu(&mut self, ui: &mut egui::Ui, ms: u64) {
        ui.set_min_width(230.0);
        ui.label(
            RichText::new(t!("A-B tekrar", "A-B repeat"))
                .size(12.0)
                .color(theme::p().secondary),
        );
        let mut done = false;
        if ui
            .button(tf!("A noktası: {}", "Point A: {}", fmt_time(ms)))
            .clicked()
        {
            self.player.set_loop(None);
            self.loop_a = Some(ms);
            done = true;
        }
        if let Some(a) = self.loop_a {
            if ui
                .button(tf!("B noktası: {}", "Point B: {}", fmt_time(ms)))
                .clicked()
            {
                self.set_loop_b(a, ms);
                done = true;
            }
        }
        if (self.loop_a.is_some() || self.pstat.ab.is_some())
            && ui.button(t!("Tekrarı kaldır", "Clear repeat")).clicked()
        {
            self.clear_loop();
            done = true;
        }
        if done {
            ui.close_menu();
        }
    }

    fn set_loop_b(&mut self, a: u64, b: u64) {
        let (a, b) = (a.min(b), a.max(b));
        self.loop_a = None;
        if b - a < 500 {
            self.notify(
                t!(
                    "A ve B arası en az yarım saniye olmalı",
                    "A and B must be at least half a second apart"
                ),
                true,
            );
            return;
        }
        self.player
            .set_loop(Some((Duration::from_millis(a), Duration::from_millis(b))));
        self.notify(
            tf!(
                "{} – {} arası tekrarlanıyor (Ctrl+B: bitir)",
                "Repeating {} – {} (Ctrl+B to stop)",
                fmt_time(a),
                fmt_time(b)
            ),
            false,
        );
    }

    pub(super) fn clear_loop(&mut self) {
        self.loop_a = None;
        self.player.set_loop(None);
    }

    /// Ctrl+B: A → B → kapat
    pub(super) fn loop_step(&mut self) {
        if self.current().is_none() {
            return;
        }
        let pos = self.pos_ms();
        if self.pstat.ab.is_some() {
            self.clear_loop();
            self.notify(t!("A-B tekrar kapandı", "A-B repeat off"), false);
        } else if let Some(a) = self.loop_a {
            self.set_loop_b(a, pos);
        } else {
            self.loop_a = Some(pos);
            self.notify(
                tf!(
                    "A noktası {}; bitişte yine Ctrl+B",
                    "Point A at {}; press Ctrl+B again at the end",
                    fmt_time(pos)
                ),
                false,
            );
        }
    }

    pub(super) fn bar_info(&mut self, ui: &mut egui::Ui, r: Rect, wide: bool) {
        let p = theme::p();
        let Some(t) = self.current().cloned() else {
            ui.painter().text(
                pos2(r.left() + 6.0, r.center().y),
                Align2::LEFT_CENTER,
                t!("Çalan bir şey yok", "Nothing playing"),
                theme::regular(12.0),
                p.secondary,
            );
            return;
        };
        let side = theme::r(30.0, 52.0);
        let art = Rect::from_min_size(pos2(r.left(), r.center().y - side / 2.0), vec2(side, side));
        let tex = t
            .art_url(if p.classic { "t67x67" } else { "t300x300" })
            .and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 0.0, false);
        let aresp = ui
            .interact(art, ui.id().with("bar_art"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Şimdi çalan ekranı (Ctrl+P)", "Now playing screen (Ctrl+P)"));
        if aresp.hovered() {
            ui.painter()
                .rect_filled(art, widgets::art_radius(art, 0.0), Color32::from_black_alpha(120));
            icons::paint(
                ui.painter(),
                Icon::Fullscreen,
                Rect::from_center_size(art.center(), vec2(14.0, 14.0)),
                Color32::WHITE,
            );
        }
        if aresp.clicked() {
            self.toggle_now();
        }
        aresp.context_menu(|ui| {
            let mut acts = Vec::new();
            self.track_menu(ui, &t, None, &mut acts);
            self.apply_acts(acts);
        });
        let n_icons = if wide || p.classic { 3.0 } else { 2.0 };
        let tx = art.right() + 12.0;
        let icons_w = n_icons * 28.0 + 4.0;
        let tw = (r.right() - tx - icons_w - 6.0).max(40.0);
        // sette üçüncü satır: şu an çalan bölüm
        let chapter = self.chapter_now().filter(|_| !p.classic).map(str::to_owned);
        // klasikte SoundCloud gibi sanatçı üstte; diğerlerinde başlık üstte ve kalın
        let (ty, ay) = if p.classic {
            (r.center().y + 1.0, r.center().y - 15.0)
        } else {
            let up = if chapter.is_some() { 9.0 } else { 0.0 };
            (r.center().y - 18.0 - up, r.center().y + 2.0 - up)
        };
        if let Some(name) = chapter {
            let g = one_line(ui, &name, theme::regular(12.0), p.accent, tw);
            let cr = Rect::from_min_size(pos2(tx, r.center().y + 10.0), g.size());
            ui.painter().galley(cr.min, g, p.accent);
            if ui
                .interact(cr, ui.id().with("bar_chapter"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!(
                    "Setin bölümleri (Shift+← / →: atla)",
                    "Chapters of this set (Shift+← / → to skip)"
                ))
                .clicked()
            {
                self.open_set();
            }
        }
        // üstüne gelince uzun adlar kayarak okunur
        let over = ui.rect_contains_pointer(Rect::from_min_max(pos2(tx, r.top()), pos2(tx + tw, r.bottom())));
        let font = theme::regular(theme::r(11.0, 12.5));
        let artist_rect = widgets::sliding(ui, pos2(tx, ay), t.artist(), font, p.secondary, tw, over);
        if ui
            .interact(artist_rect, ui.id().with("bar_artist"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.open_artist_of(&t);
        }
        let mut ttx = tx;
        if t.is_explicit() {
            ttx += widgets::explicit_badge(ui.painter(), pos2(ttx, ty + 9.0));
        }
        let font = if p.classic {
            theme::regular(12.0)
        } else {
            theme::bold(14.0)
        };
        let title_rect = widgets::sliding(ui, pos2(ttx, ty), t.title(), font, p.text, tw - (ttx - tx), over);
        self.book.foot = Some(Rect::from_min_max(art.left_top(), title_rect.max));
        if ui
            .interact(title_rect, ui.id().with("bar_title"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Parça sayfası ve yorumlar", "Track page and comments"))
            .clicked()
        {
            self.open_track(t.clone());
        }
        // kalp, "+", takip
        let slot = |k: f32| {
            Rect::from_center_size(
                pos2(r.right() - icons_w + 16.0 + k * 28.0, r.center().y),
                vec2(26.0, 26.0),
            )
        };
        let liked = self.is_liked(t.id);
        if widgets::hit_icon(
            ui,
            slot(0.0),
            ui.id().with("bar_heart"),
            if liked { Icon::Heart } else { Icon::HeartLine },
            if liked { p.accent } else { p.text },
            p.accent,
        )
        .on_hover_text(super::pages::like_tip(liked))
        .clicked()
        {
            self.toggle_like(&t);
        }
        self.add_button(ui, slot(1.0), &t, ui.id().with("bar_add"), false);
        if n_icons > 2.0 {
            if let Some(a) = Artist::of(&t) {
                let follows = self.is_following(a.id);
                if widgets::hit_icon(
                    ui,
                    slot(2.0),
                    ui.id().with("bar_follow"),
                    Icon::Person,
                    if follows { p.accent } else { p.text },
                    p.accent,
                )
                .on_hover_text(if follows {
                    t!("Sanatçıyı takipten çık", "Unfollow the artist")
                } else {
                    t!("Sanatçıyı takip et", "Follow the artist")
                })
                .clicked()
                {
                    self.toggle_follow(a);
                }
            }
        }
    }

    /// Sağdaki araçlar; en sağda ekolayzer
    pub(super) fn bar_tools(&mut self, ui: &mut egui::Ui, r: Rect, wide: bool) {
        let p = theme::p();
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(Layout::right_to_left(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 2.0;
        let ui = &mut child;
        // ekolayzer: çubuğun en sağında, açıkken vurgu renginde
        let eq_on = self.settings.eq.enabled;
        let eq = icons::button(ui, Icon::Sliders, 32.0, eq_on || self.sound == Some(SoundTab::Eq))
            .on_hover_text(if eq_on {
                t!("Ekolayzer açık (Ctrl+E)", "Equalizer on (Ctrl+E)")
            } else {
                t!("Ekolayzer (Ctrl+E)", "Equalizer (Ctrl+E)")
            });
        if eq.clicked() {
            self.toggle_sound(SoundTab::Eq);
        }
        self.speed_button(ui);
        self.more_button(ui);
        if let Some(a) = self.air_now() {
            let tip = t!("Ortam sesleri açık", "Ambience is on");
            let open = self.sound == Some(SoundTab::Air);
            if icons::button(ui, air_icon(a), 30.0, true)
                .on_hover_text(tip)
                .clicked()
            {
                self.sound = (!open).then_some(SoundTab::Air);
            }
        }
        if let Some(when) = self.alarm_label() {
            let tip = tf!("Müzikle uyan: {}", "Wake up to music: {}", when);
            if icons::button(ui, Icon::Alarm, 30.0, true)
                .on_hover_text(tip)
                .clicked()
            {
                self.waker.open = true;
            }
        }
        if self.sleep != Sleep::Off {
            self.sleep_icon(ui);
        }
        self.focus_icon(ui);
        if icons::button(ui, Icon::Queue, 28.0, self.queue_open)
            .on_hover_text(t!("Sıradaki (Ctrl+Q)", "Next up (Ctrl+Q)"))
            .clicked()
        {
            self.queue_open = !self.queue_open;
        }
        let lyr = self.now.open && self.now.tab == NowTab::Lyrics;
        if icons::button(ui, Icon::Lyrics, 28.0, lyr)
            .on_hover_text(t!("Şarkı sözleri (Ctrl+T)", "Lyrics (Ctrl+T)"))
            .clicked()
        {
            if lyr {
                self.close_now();
            } else {
                self.open_now(NowTab::Lyrics);
            }
        }
        self.volume_control(ui, wide);
        if self.settings.bar_viz != BarViz::Off && self.current().is_some() {
            let (vr, resp) = ui.allocate_exact_size(vec2(64.0, 26.0), Sense::click());
            match self.settings.bar_viz {
                BarViz::Spectrum => {
                    let bands: Vec<f32> = self
                        .viz_bands
                        .chunks(4)
                        .map(|c| c.iter().copied().fold(0.0, f32::max))
                        .collect();
                    widgets::draw_spectrum(ui.painter(), vr, &bands, p.accent, 2.0);
                }
                BarViz::Wave => widgets::draw_scope(ui.painter(), vr, &self.viz_scope, p.accent, 1.5),
                BarViz::Off => {}
            }
            let mut tip = t!(
                "Tıkla: görselleştirici türünü değiştir",
                "Click: change visualizer"
            )
            .to_owned();
            if !self.badge.is_empty() {
                tip = format!("{}\n{}", self.badge, tip);
            }
            if resp.on_hover_text(tip).clicked() {
                self.settings.bar_viz = match self.settings.bar_viz {
                    BarViz::Spectrum => BarViz::Wave,
                    _ => BarViz::Spectrum,
                };
                self.save_settings();
            }
        }
    }

    /// "…": uyku zamanlayıcısı, mini oynatıcı, görselleştirici, A-B tekrar, birlikte dinle
    fn more_button(&mut self, ui: &mut egui::Ui) {
        let resp = icons::button(ui, Icon::More, 28.0, false).on_hover_text(t!("Daha fazla", "More"));
        let popup = ui.make_persistent_id("bar_more");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let mut pick = 0u8;
        let mut sleep = None;
        egui::popup_above_or_below_widget(
            ui,
            popup,
            &resp,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                use super::header::menu_row;
                ui.set_min_width(230.0);
                for (k, icon, text) in [
                    (
                        1u8,
                        Icon::Mini,
                        t!("Mini oynatıcı (Ctrl+M)", "Mini player (Ctrl+M)"),
                    ),
                    (
                        9,
                        Icon::Pill,
                        t!("Köşe hapı (Ctrl+Shift+M)", "Corner pill (Ctrl+Shift+M)"),
                    ),
                    (2, Icon::Viz, t!("Görselleştirici", "Visualizer")),
                    (
                        3,
                        Icon::Fullscreen,
                        t!("Şimdi çalan ekranı", "Now playing screen"),
                    ),
                    (4, Icon::Repeat, t!("A-B tekrar (Ctrl+B)", "A-B repeat (Ctrl+B)")),
                    (5, Icon::Radio, t!("Bu parçadan radyo", "Radio from this track")),
                    (8, Icon::Mic, t!("Karaoke", "Karaoke")),
                    (10, Icon::Drop, t!("Ortam sesleri", "Ambience")),
                    (11, Icon::Alarm, t!("Müzikle uyan", "Wake up to music")),
                    (12, Icon::Clock, t!("Odaklan", "Focus")),
                    (13, Icon::Picture, t!("Sahne", "Scene")),
                    (6, Icon::People, t!("Birlikte dinle", "Listen together")),
                    (
                        7,
                        Icon::Comment,
                        if self.settings.flow_comments {
                            t!("Akan yorumları kapat", "Hide flowing comments")
                        } else {
                            t!("Akan yorumları aç", "Show flowing comments")
                        },
                    ),
                ] {
                    if menu_row(ui, icon, text).clicked() {
                        pick = k;
                    }
                }
                ui.separator();
                ui.label(
                    RichText::new(t!("Uyku zamanlayıcısı", "Sleep timer"))
                        .size(12.0)
                        .color(theme::p().secondary),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for mins in [15u64, 30, 45, 60, 90] {
                        if widgets::chip(ui, &tf!("{} dk", "{} min", mins), false).clicked() {
                            sleep = Some(Sleep::At(Instant::now() + Duration::from_secs(mins * 60)));
                        }
                    }
                    if widgets::chip(
                        ui,
                        t!("Parça bitince", "End of track"),
                        self.sleep == Sleep::EndOfTrack,
                    )
                    .clicked()
                    {
                        sleep = Some(Sleep::EndOfTrack);
                    }
                    if self.sleep != Sleep::Off && widgets::chip(ui, t!("Kapat", "Off"), false).clicked() {
                        sleep = Some(Sleep::Off);
                    }
                });
            },
        );
        if let Some(s) = sleep {
            self.sleep = s;
        }
        if pick != 0 || sleep.is_some() {
            ui.memory_mut(|m| m.close_popup());
        }
        match pick {
            1 => self.set_mini(true),
            2 => {
                self.close_now();
                self.open_visualizer();
            }
            3 => self.toggle_now(),
            4 => self.loop_step(),
            5 => {
                if let Some(t) = self.current().cloned() {
                    self.start_radio(t);
                }
            }
            6 => self.jam.open = true,
            8 => self.open_karaoke(),
            9 => self.set_pill(true),
            10 => self.sound = Some(SoundTab::Air),
            11 => self.waker.open = true,
            12 => {
                self.close_now();
                self.open_calm(CalmTab::Focus);
            }
            13 => self.open_scene(false),
            7 => {
                let on = !self.settings.flow_comments;
                self.set_flow(on);
            }
            _ => {}
        }
    }

    /// Hız düğmesi: "1x"; efekt paneli açılır (hız, ton, yankı, 8D, vokal kısma)
    fn speed_button(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let s = &self.settings;
        let v = s.speed;
        let text = if (v - v.round()).abs() < 0.001 {
            format!("{v:.0}x")
        } else {
            format!("{v}x")
        };
        let active = (v - 1.0).abs() > 0.001
            || s.reverb > 0.0
            || s.pan8d
            || s.pitch.abs() > 0.01
            || s.vocal_cut > 0.0
            || self.sound == Some(SoundTab::Fx);
        let g = ui.painter().layout_no_wrap(
            text,
            theme::bold(11.0),
            if active { p.accent } else { p.secondary },
        );
        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 12.0, 28.0), Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(r.shrink2(vec2(0.0, 3.0)), theme::r(3.0, 8.0), p.surface_hi);
        }
        ui.painter().galley(r.center() - g.size() / 2.0, g, p.text);
        let own = self.has_own_sound();
        if own {
            let at = pos2(r.center().x, r.bottom() - 2.0);
            ui.painter().circle_filled(at, 2.0, p.accent);
        }
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if own {
                t!(
                    "Bu şarkı kendi sesiyle çalıyor",
                    "This song plays with its own sound"
                )
            } else {
                t!(
                    "Hız ve efektler (nightcore, slowed, 8D, ton…)",
                    "Speed and effects (nightcore, slowed, 8D, pitch…)"
                )
            })
            .clicked()
        {
            self.toggle_sound(SoundTab::Fx);
        }
    }

    /// Ses: ikon + (yer varsa) yatay kaydırıcı; tekerlekle de değişir. Dar pencerede kaydırıcı üstüne gelince açılır.
    pub(super) fn volume_control(&mut self, ui: &mut egui::Ui, wide: bool) {
        let p = theme::p();
        let shown = if self.muted { 0.0 } else { self.volume };
        let mut area: Option<egui::Response> = None;
        if wide {
            let (r, resp) = ui.allocate_exact_size(vec2(84.0, 28.0), Sense::click_and_drag());
            let line = Rect::from_center_size(r.center(), vec2(r.width() - 12.0, 4.0));
            if let Some(pp) = resp
                .interact_pointer_pos()
                .filter(|_| resp.dragged() || resp.clicked())
            {
                self.set_volume(((pp.x - line.left()) / line.width()).clamp(0.0, 1.0));
            }
            if resp.drag_stopped() || resp.clicked() {
                self.save_settings();
            }
            let v = if self.muted { 0.0 } else { self.volume };
            let x = line.left() + v * line.width();
            ui.painter().rect_filled(line, 2.0, p.surface_hi);
            ui.painter().rect_filled(
                Rect::from_min_max(line.min, pos2(x, line.bottom())),
                2.0,
                p.accent,
            );
            let hov = resp.hovered() || resp.dragged();
            ui.painter()
                .circle_filled(pos2(x, line.center().y), if hov { 6.0 } else { 4.5 }, p.text);
            area = Some(
                resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tf!("Ses %{}", "Volume {}%", (v * 100.0).round() as u32)),
            );
        }
        let icon = if shown == 0.0 { Icon::Mute } else { Icon::Volume };
        let by = self.ducked_by();
        let mut resp = icons::button(ui, icon, 28.0, by.is_some());
        if let Some(by) = by {
            resp = resp.on_hover_text(match by.as_str() {
                "" => t!(
                    "Başka bir ses var, müzik kısıldı",
                    "Another sound is playing, the music is down"
                )
                .to_owned(),
                by => tf!(
                    "{} konuşuyor, müzik kısıldı",
                    "{} is talking, the music is down",
                    by
                ),
            });
        }
        if resp.clicked() {
            self.muted = !self.muted;
            self.apply_volume();
        }
        if resp.secondary_clicked() {
            // takılanlar değişmiş olabilir: liste yeniden sorulsun
            ui.data_mut(|d| d.remove::<Vec<String>>(egui::Id::new("output_menu")));
        }
        resp.context_menu(|ui| self.output_menu(ui));
        let over = resp.hovered() || area.as_ref().is_some_and(|a| a.hovered());
        if over {
            let wheel = ui.input(|i| i.raw_scroll_delta.y);
            if wheel != 0.0 {
                let v = self.volume + 0.05 * wheel.signum();
                self.set_volume(v);
                self.save_settings();
            }
        }
        if !wide {
            self.volume_popup(ui, &resp);
        }
    }

    /// Dar pencere: ikonun üstünde dikey kaydırıcı (SoundCloud gibi)
    fn volume_popup(&mut self, ui: &mut egui::Ui, resp: &egui::Response) {
        let id = ui.make_persistent_id("vol_pop");
        let pop_rect = Rect::from_center_size(
            pos2(resp.rect.center().x, resp.rect.top() - 76.0),
            vec2(40.0, 136.0),
        );
        let open_before: bool = ui.data(|d| d.get_temp(id).unwrap_or(false));
        let pointer_in = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|hp| pop_rect.expand(8.0).contains(hp) || resp.rect.expand(4.0).contains(hp));
        let dragging = ui.input(|i| i.pointer.any_down());
        let open = resp.hovered() || (open_before && (pointer_in || dragging));
        ui.data_mut(|d| d.insert_temp(id, open));
        if !open {
            return;
        }
        egui::Area::new(id.with("area"))
            .fixed_pos(pop_rect.min)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                widgets::popup_frame()
                    .inner_margin(egui::Margin::symmetric(10.0, 12.0))
                    .show(ui, |ui| {
                        ui.spacing_mut().slider_width = 108.0;
                        let s = ui.add(
                            egui::Slider::new(&mut self.volume, 0.0..=1.0)
                                .vertical()
                                .show_value(false)
                                .trailing_fill(true),
                        );
                        if s.changed() {
                            self.muted = false;
                            self.apply_volume();
                        }
                        if s.drag_stopped() || (s.changed() && !s.dragged()) {
                            self.save_settings();
                        }
                    });
            });
    }

    fn sleep_label(&self) -> String {
        match self.sleep {
            Sleep::Off => t!("Ayarla", "Set").to_owned(),
            Sleep::EndOfTrack => t!("Parça bitince", "End of track").to_owned(),
            Sleep::At(t) => {
                let mins = t.saturating_duration_since(Instant::now()).as_secs().div_ceil(60);
                tf!("{} dk sonra", "In {} min", mins)
            }
        }
    }

    /// Oynatıcı çubuğunda: yalnızca zamanlayıcı kuruluyken görünen ay simgesi
    fn sleep_icon(&mut self, ui: &mut egui::Ui) {
        let tip = tf!("Uyku zamanlayıcısı: {}", "Sleep timer: {}", self.sleep_label());
        let resp = icons::button(ui, Icon::Moon, 28.0, true).on_hover_text(tip);
        self.sleep_popup(ui, &resp);
    }

    /// Ayarlarda: durumu yazan düğme
    pub(super) fn sleep_button(&mut self, ui: &mut egui::Ui) {
        let resp = widgets::pill(ui, &self.sleep_label(), self.sleep != Sleep::Off);
        self.sleep_popup(ui, &resp);
    }

    fn sleep_popup(&mut self, ui: &mut egui::Ui, resp: &egui::Response) {
        let p = theme::p();
        let popup = ui.make_persistent_id("sleep_popup");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let mut choice = None;
        egui::popup_above_or_below_widget(
            ui,
            popup,
            resp,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(180.0);
                ui.label(
                    RichText::new(t!("Uyku zamanlayıcısı", "Sleep timer"))
                        .size(12.0)
                        .color(p.secondary),
                );
                for mins in [15u64, 30, 45, 60, 90] {
                    if ui.button(tf!("{} dakika", "{} minutes", mins)).clicked() {
                        choice = Some(Sleep::At(Instant::now() + Duration::from_secs(mins * 60)));
                    }
                }
                if ui.button(t!("Parça bitince", "End of track")).clicked() {
                    choice = Some(Sleep::EndOfTrack);
                }
                if ui.button(t!("Kapat", "Off")).clicked() {
                    choice = Some(Sleep::Off);
                }
            },
        );
        if let Some(c) = choice {
            self.sleep = c;
        }
    }
}

/// Ortadan simetrik dalga formu: çalınan kısım vurgu renginde, imlece kadar olan ara tonda
fn draw_wave(
    pt: &egui::Painter,
    r: Rect,
    samples: &[f32],
    played: f32,
    hover: Option<f32>,
    loading: Option<f32>,
) {
    let p = theme::p();
    let (bar, gap) = (2.0, 1.5);
    let n = ((r.width() + gap) / (bar + gap)).floor().max(1.0) as usize;
    if samples.is_empty() {
        return;
    }
    let idle = super::pages::wave_idle();
    for i in 0..n {
        let f = (i as f32 + 0.5) / n as f32;
        let a = i * samples.len() / n;
        let b = ((i + 1) * samples.len() / n).clamp(a + 1, samples.len());
        let amp = samples[a..b]
            .iter()
            .copied()
            .fold(0.0f32, f32::max)
            .clamp(0.06, 1.0);
        let col = if f <= played {
            p.accent
        } else if hover.is_some_and(|h| f <= h) {
            theme::mix(p.accent, idle, 0.45)
        } else if loading.is_some_and(|l| f > l) {
            theme::fade(idle, 0.45)
        } else {
            idle
        };
        let h = amp * r.height();
        let x = r.left() + i as f32 * (bar + gap);
        pt.rect_filled(
            Rect::from_min_size(pos2(x, r.center().y - h / 2.0), vec2(bar, h)),
            1.0,
            col,
        );
    }
}
