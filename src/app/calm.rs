//! Rust, app/calm.rs, "Kendine zaman" — odak turları (bkz. focus.rs) ve uykuya dalma: yavaşça kısılan müzik, ardından süren
//! ortam sesi, kararan ekran

use super::airpanel::air_icon;
use super::pages::Act;
use super::widgets;
use super::{App, Page, Sleep, View};
use crate::ambience::Air;
use crate::focus::{self, Clock, Phase};
use crate::icons::{self, Icon};
use crate::theme;
use crate::util::next_rand;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum CalmTab {
    #[default]
    Focus,
    Sleep,
}

/// Uykuya kalan seçenekler, dakika
const NAPS: [u64; 6] = [15, 30, 45, 60, 90, 120];

fn clock_text(d: Duration) -> String {
    // 24:59,4 ekranda 25:00 görünsün: saniye bitince değişir
    let s = d.as_millis().div_ceil(1000) as u64;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

fn mins_text(m: u32) -> String {
    match (m / 60, m % 60) {
        (0, m) => tf!("{} dk", "{} min", m),
        (h, 0) => tf!("{} sa", "{} h", h),
        (h, m) => tf!("{} sa {} dk", "{} h {} min", h, m),
    }
}

/// Tepeden başlayan yay
fn arc(p: &egui::Painter, c: Pos2, r: f32, from: f32, to: f32, s: Stroke) {
    let n = ((to - from).abs() * 120.0).ceil().max(2.0) as usize;
    let at = |k: usize| from + (to - from) * k as f32 / n as f32;
    let pts = (0..=n).map(|k| c + Vec2::angled(-PI / 2.0 + TAU * at(k)) * r);
    p.add(Shape::line(pts.collect(), s));
}

impl App {
    pub(super) fn open_calm(&mut self, tab: CalmTab) {
        self.calm = tab;
        if self.page.view != View::Calm {
            self.navigate(Page::simple(View::Calm));
        }
    }

    /// Her karede: birlikte dinlerken odak turu herkesin müziğini durdurmasın
    pub(super) fn sync_focus(&mut self) {
        let shared = self.jam.active();
        self.focus.with(|s| s.shared = shared);
    }

    fn focus_clock(&self) -> Option<Clock> {
        self.focus.with(|s| s.clock.clone())
    }

    pub(super) fn focus_on(&self) -> bool {
        self.focus.with(|s| s.clock.is_some())
    }

    pub(super) fn start_focus(&mut self) {
        let ctx = self.ctx.clone();
        self.focus
            .start(self.settings.focus, move || ctx.request_repaint());
    }

    pub(super) fn calm_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let sa = self.page_scroll(("calm", self.calm as u8));
        let out = sa.show(ui, |ui| {
            ui.set_width(ui.available_width() - theme::SCROLL_GUTTER);
            ui.add_space(24.0);
            let title = t!("Kendine zaman", "Time for yourself");
            ui.label(RichText::new(title).font(theme::bold(28.0)).color(p.text));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (tab, name) in [
                    (CalmTab::Focus, t!("Odaklan", "Focus")),
                    (CalmTab::Sleep, t!("Uykuya dal", "Fall asleep")),
                ] {
                    if widgets::chip(ui, name, self.calm == tab).clicked() {
                        self.calm = tab;
                    }
                }
            });
            ui.add_space(18.0);
            let w = ui.available_width();
            let two = w > 820.0;
            let (gap, h) = (18.0, 540.0);
            let lw = if two { (w - gap) * 0.5 } else { w };
            let tab = self.calm;
            let (row, _) =
                ui.allocate_exact_size(vec2(w, if two { h } else { h * 2.0 + gap }), Sense::hover());
            let left = Rect::from_min_size(row.min, vec2(lw, h));
            let right = match two {
                true => Rect::from_min_max(pos2(left.right() + gap, row.top()), row.max),
                false => Rect::from_min_size(pos2(row.left(), left.bottom() + gap), vec2(w, h)),
            };
            match tab {
                CalmTab::Focus => self.focus_ring(ui, left),
                CalmTab::Sleep => self.sleep_card(ui, left),
            }
            ui.painter().rect_filled(right, theme::r(4.0, 20.0), p.card);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("calm_side", tab as u8))
                    .max_rect(right.shrink2(vec2(24.0, 20.0)))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            match tab {
                CalmTab::Focus => self.focus_side(&mut child, acts),
                CalmTab::Sleep => self.sleep_side(&mut child),
            }
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
    }

    // ---------- odak

    /// Büyük halka: kalan süre, turlar, düğmeler
    fn focus_ring(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let plan = self.settings.focus;
        let clock = self.focus_clock();
        let now = Instant::now();
        let (phase, left, whole, round, running) = match &clock {
            Some(c) => (c.phase, c.left(now), c.length(), c.round, c.running()),
            None => {
                let d = Duration::from_secs(plan.work as u64 * 60);
                (Phase::Work, d, d, 0, false)
            }
        };
        let rounds = clock.as_ref().map_or(plan.rounds, |c| c.plan.rounds);
        // mola sakin bir yeşile döner
        let calm = Color32::from_rgb(52, 190, 150);
        let hue = if phase == Phase::Rest { calm } else { p.accent };
        ui.painter().rect_filled(r, theme::r(4.0, 20.0), p.card);
        widgets::shaded(ui.painter(), r, theme::r(4.0, 20.0), |x, y| {
            let d = ((x - 0.5).powi(2) + (y - 0.42).powi(2)).sqrt();
            theme::fade(hue, (0.20 - d * 0.34).max(0.0))
        });
        let c = pos2(r.center().x, r.top() + 212.0);
        let radius = 158.0;
        let q = ui.painter();
        q.circle_stroke(c, radius, Stroke::new(12.0_f32, theme::fade(p.text, 0.09)));
        let f = 1.0 - left.as_secs_f32() / whole.as_secs_f32().max(1.0);
        if clock.is_some() {
            arc(q, c, radius, f, 1.0, Stroke::new(12.0_f32, hue));
            for k in [f, 1.0] {
                let tip = c + Vec2::angled(-PI / 2.0 + TAU * k) * radius;
                q.circle_filled(tip, 6.0, hue);
            }
        }
        let name = match (phase, clock.is_some(), running) {
            (_, true, false) => t!("Duraklatıldı", "Paused").to_owned(),
            (Phase::Rest, ..) => t!("Mola", "Break").to_owned(),
            (Phase::Work, true, _) => t!("Odak", "Focus").to_owned(),
            _ => tf!("{} tur", "{} rounds", rounds),
        };
        let mid = Align2::CENTER_CENTER;
        q.text(c - vec2(0.0, 52.0), mid, name, theme::bold(16.0), hue);
        q.text(
            c + vec2(0.0, 2.0),
            mid,
            clock_text(left),
            theme::bold(64.0),
            p.text,
        );
        let small = match phase {
            _ if clock.is_none() => tf!("aralarda {} dk mola", "{} min breaks between", plan.rest),
            Phase::Rest => tf!("sonra {} dk odak", "then {} min of focus", plan.work),
            Phase::Work if round >= rounds => t!("son tur", "last round").to_owned(),
            Phase::Work => tf!("sonra {} dk mola", "then a {} min break", plan.rest),
        };
        q.text(c + vec2(0.0, 50.0), mid, small, theme::regular(13.5), p.secondary);
        // turlar
        let gap = 20.0;
        let x0 = c.x - gap * (rounds as f32 - 1.0) / 2.0;
        for k in 0..rounds {
            let at = pos2(x0 + gap * k as f32, c.y + radius + 34.0);
            let done = k + 1 < round || k + 1 == round && phase == Phase::Rest;
            if done {
                q.circle_filled(at, 5.0, p.accent);
            } else if k + 1 == round {
                q.circle_filled(at, 3.0, p.accent);
                q.circle_stroke(at, 6.0, Stroke::new(1.5_f32, p.accent));
            } else {
                q.circle_filled(at, 4.0, theme::fade(p.text, 0.18));
            }
        }
        // düğmeler
        let row = Rect::from_center_size(pos2(r.center().x, r.bottom() - 62.0), vec2(300.0, 38.0));
        let mut x = match clock {
            Some(_) => row.left(),
            None => row.center().x - 80.0,
        };
        let mut btn = |ui: &mut egui::Ui, name: &str, strong: bool, w: f32| {
            let b = Rect::from_min_size(pos2(x, row.top()), vec2(w, 38.0));
            x = b.right() + 10.0;
            let resp = ui
                .interact(b, ui.id().with(("focus_btn", name)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let (fill, ink) = match (strong, resp.hovered()) {
                (true, h) => (
                    if h {
                        theme::mix(p.accent, Color32::WHITE, 0.12)
                    } else {
                        p.accent
                    },
                    p.on_accent,
                ),
                (false, h) => (if h { p.surface_hi } else { p.surface }, p.text),
            };
            ui.painter().rect_filled(b, theme::r(4.0, 19.0), fill);
            ui.painter()
                .text(b.center(), Align2::CENTER_CENTER, name, theme::bold(14.0), ink);
            resp.clicked()
        };
        if clock.is_none() {
            if btn(ui, t!("Başla", "Start"), true, 160.0) {
                self.start_focus();
            }
        } else {
            let name = if running {
                t!("Duraklat", "Pause")
            } else {
                t!("Sürdür", "Resume")
            };
            if btn(ui, name, true, 120.0) {
                self.focus.toggle();
            }
            if btn(ui, t!("Atla", "Skip"), false, 80.0) {
                self.focus.skip();
            }
            if btn(ui, t!("Bitir", "Finish"), false, 80.0) {
                self.focus.stop();
            }
        }
        if running {
            // saniye değişince yeniden çiz
            let ms = left.subsec_millis().max(15) as u64;
            ui.ctx().request_repaint_after(Duration::from_millis(ms + 5));
        }
    }

    fn focus_side(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let busy = self.focus_on();
        let was = self.settings.focus;
        let f = &mut self.settings.focus;
        ui.add_enabled_ui(!busy, |ui| {
            for (name, list, v) in [
                (t!("Odak", "Focus"), &[15u32, 25, 45, 60, 90][..], &mut f.work),
                (t!("Mola", "Break"), &[3, 5, 10, 15, 20][..], &mut f.rest),
            ] {
                row(ui, name, |ui| {
                    for m in list {
                        if widgets::chip(ui, &tf!("{} dk", "{} min", m), *v == *m).clicked() {
                            *v = *m;
                        }
                    }
                });
            }
            row(ui, t!("Tur", "Rounds"), |ui| {
                for n in [1u32, 2, 3, 4, 6, 8] {
                    if widgets::chip(ui, &n.to_string(), f.rounds == n).clicked() {
                        f.rounds = n;
                    }
                }
            });
        });
        ui.add_space(4.0);
        let (hush, bell) = (
            t!("Molada müzik dursun", "Pause music on breaks"),
            t!("Turda çan çalsın", "Bell between rounds"),
        );
        if ui.available_width() > 470.0 {
            widgets::hrow(ui, 32.0, |ui| {
                switch_in(ui, &mut f.hush, hush);
                ui.add_space(20.0);
                switch_in(ui, &mut f.bell, bell);
            });
        } else {
            switch(ui, &mut f.hush, hush);
            switch(ui, &mut f.bell, bell);
        }
        if self.settings.focus != was {
            let plan = self.settings.focus;
            // süren turda da geçerli: çan ve molada susma
            self.focus.with(|s| {
                if let Some(c) = &mut s.clock {
                    (c.plan.hush, c.plan.bell) = (plan.hush, plan.bell);
                }
            });
            self.save_settings();
        }
        ui.add_space(10.0);
        self.air_row(ui);
        ui.add_space(8.0);
        row(ui, t!("Müzik", "Music"), |ui| {
            for q in ["lofi beats", "ambient", "piano", "synthwave"] {
                if widgets::chip(ui, q, false).clicked() {
                    acts.push(Act::Search(q.to_owned()));
                }
            }
        });
        ui.add_space(12.0);
        self.focus_week(ui);
    }

    /// Bugün ve son yedi gün
    fn focus_week(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let today = focus::today();
        let (days, streak, now) = self.focus.with(|s| {
            let now = s.clock.as_ref().map_or(0, |c| c.worked(Instant::now()));
            let days: Vec<u32> = (0..7).map(|k| s.log.of(today - 6 + k)).collect();
            (days, s.log.streak(today), now)
        });
        let sum = days[6] + now;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
        let q = ui.painter();
        let head = match sum {
            0 => t!("Bugün henüz başlamadın", "Nothing yet today").to_owned(),
            m => tf!("Bugün {}", "{} today", mins_text(m)),
        };
        q.text(
            r.min + vec2(0.0, 12.0),
            Align2::LEFT_TOP,
            head,
            theme::bold(16.0),
            p.text,
        );
        let text = match streak {
            0 | 1 => t!("Son yedi gün sağda", "The last seven days on the right").to_owned(),
            n => tf!("{} gündür üst üste", "{} days in a row", n),
        };
        q.text(
            r.min + vec2(0.0, 36.0),
            Align2::LEFT_TOP,
            text,
            theme::regular(13.0),
            p.secondary,
        );
        let max = days.iter().copied().max().unwrap_or(0).max(sum).max(30) as f32;
        let (bw, gap) = (16.0, 9.0);
        let x0 = r.right() - 7.0 * bw - 6.0 * gap;
        for (k, m) in days.iter().enumerate() {
            let m = if k == 6 { sum } else { *m };
            let x = x0 + k as f32 * (bw + gap);
            let base = r.bottom() - 18.0;
            let h = (m as f32 / max * 50.0).max(3.0);
            let bar = Rect::from_min_max(pos2(x, base - h), pos2(x + bw, base));
            let c = match (k, m) {
                (_, 0) => theme::fade(p.text, 0.12),
                (6, _) => p.accent,
                _ => theme::mix(p.accent, p.surface, 0.45),
            };
            q.rect_filled(bar, 4.0, c);
            let day = super::wakeup::day_name(today - 6 + k as i64 + 3);
            q.text(
                pos2(x + bw / 2.0, r.bottom()),
                Align2::CENTER_BOTTOM,
                day,
                theme::regular(10.5),
                p.faint,
            );
        }
    }

    /// Alt çubukta: kalan dakikalar halkanın içinde
    pub(super) fn focus_icon(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.focus_clock() else { return };
        let p = theme::p();
        let now = Instant::now();
        let left = c.left(now);
        let (r, resp) = ui.allocate_exact_size(vec2(32.0, 30.0), Sense::click());
        let hue = match c.phase {
            Phase::Work => p.accent,
            Phase::Rest => Color32::from_rgb(52, 190, 150),
        };
        let q = ui.painter();
        let f = 1.0 - left.as_secs_f32() / c.length().as_secs_f32().max(1.0);
        q.circle_stroke(r.center(), 11.5, Stroke::new(2.0_f32, theme::fade(p.text, 0.15)));
        arc(q, r.center(), 11.5, f, 1.0, Stroke::new(2.0_f32, hue));
        let mins = left.as_secs().div_ceil(60).to_string();
        let color = if resp.hovered() { p.text } else { p.secondary };
        q.text(r.center(), Align2::CENTER_CENTER, mins, theme::bold(10.0), color);
        let name = match c.phase {
            Phase::Work => tf!("Odak {}/{}", "Focus {}/{}", c.round, c.plan.rounds),
            Phase::Rest => t!("Mola", "Break").to_owned(),
        };
        let tip = tf!("{} · {} kaldı", "{} · {} left", name, clock_text(left));
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip)
            .clicked()
        {
            self.close_now();
            self.open_calm(CalmTab::Focus);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    // ---------- ortak: ortam sesleri

    fn air_row(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        row(ui, t!("Fonda", "Background"), |ui| {
            for a in Air::ALL {
                let on = self.air_plays(a);
                let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                let (fill, ink) = match (on, resp.hovered()) {
                    (true, _) => (p.accent, p.on_accent),
                    (_, true) => (p.surface_hi, p.text),
                    _ => (p.surface, p.secondary),
                };
                ui.painter().circle_filled(r.center(), 17.0, fill);
                icons::paint(ui.painter(), air_icon(a), r.shrink(9.5), ink);
                let resp = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(a.name());
                if resp.clicked() {
                    self.toggle_air(a);
                }
            }
        });
    }

    // ---------- uyku

    fn sleep_left(&self) -> Option<Duration> {
        match self.sleep {
            Sleep::At(t) => Some(t.saturating_duration_since(Instant::now())),
            _ => None,
        }
    }

    /// Gece göğü: ay, yıldızlar, kalan süre ve seçenekler
    fn sleep_card(&mut self, ui: &mut egui::Ui, r: Rect) {
        let rad = theme::r(4.0, 20.0);
        let (top, low) = (Color32::from_rgb(13, 16, 44), Color32::from_rgb(54, 34, 86));
        widgets::shaded(ui.painter(), r, rad, |x, y| {
            theme::mix(top, low, (y * 0.9 + x * 0.1).min(1.0))
        });
        let time = ui.input(|i| i.time) as f32;
        let q = ui.painter().with_clip_rect(r);
        // yıldızların yeri yalnızca sıralarına bağlı: kare kare zıplamazlar
        let mut seed = 0x5eed_57a5u64;
        let mut f = || (next_rand(&mut seed) % 10_000) as f32 / 10_000.0;
        for _ in 0..64 {
            let at = r.min + vec2(f() * r.width(), f().powf(1.3) * r.height() * 0.8);
            let (speed, phase, size, shine) = (0.3 + f(), f() * TAU, 0.5 + f(), 0.25 + 0.75 * f());
            let blink = 0.6 + 0.4 * (time * speed + phase).sin();
            let a = (230.0 * blink * shine) as u8;
            q.circle_filled(at, size, theme::film(Color32::WHITE, a));
        }
        // ay
        let m = r.right_top() + vec2(-98.0, 96.0);
        for (k, a) in [(64.0, 7u8), (52.0, 9), (44.0, 12)] {
            q.circle_filled(m, k, theme::film(Color32::from_rgb(255, 240, 200), a));
        }
        q.circle_filled(m, 34.0, Color32::from_rgb(252, 241, 208));
        for (dx, dy, s) in [
            (-10.0, -8.0, 7.0),
            (9.0, 4.0, 5.0),
            (-4.0, 13.0, 4.0),
            (14.0, -14.0, 3.0),
        ] {
            q.circle_filled(m + vec2(dx, dy), s, Color32::from_rgb(236, 221, 184));
        }
        let white = Color32::WHITE;
        let soft = theme::film(Color32::WHITE, 190);
        let left = self.sleep_left();
        let on = self.sleep != Sleep::Off;
        let x = r.left() + 30.0;
        let (big, line) = match (left, on) {
            (Some(d), _) => (
                clock_text(d),
                t!("sonra müzik susacak", "until the music stops").to_owned(),
            ),
            (None, true) => (
                t!("Parça bitince", "After this track").to_owned(),
                t!("müzik susacak", "the music stops").to_owned(),
            ),
            _ => (
                t!("İyi geceler", "Good night").to_owned(),
                t!("Müzik ne zaman sussun?", "When should the music stop?").to_owned(),
            ),
        };
        let size = if left.is_some() { 60.0 } else { 38.0 };
        q.text(
            pos2(x, r.top() + 232.0),
            Align2::LEFT_BOTTOM,
            big,
            theme::bold(size),
            white,
        );
        q.text(
            pos2(x, r.top() + 238.0),
            Align2::LEFT_TOP,
            line,
            theme::regular(15.0),
            soft,
        );
        // süreler
        let mut pick = None;
        let (w, h, gap) = ((r.width() - 60.0 - 20.0) / 3.0, 44.0, 10.0);
        let names = NAPS.map(|m| (Some(m), tf!("{} dk", "{} min", m)));
        for (k, (m, name)) in names.iter().enumerate() {
            let b = Rect::from_min_size(
                pos2(
                    x + (k % 3) as f32 * (w + gap),
                    r.top() + 296.0 + (k / 3) as f32 * (h + gap),
                ),
                vec2(w, h),
            );
            if night_btn(ui, b, name, false) {
                pick = m.map(|m| Sleep::At(Instant::now() + Duration::from_secs(m * 60)));
            }
        }
        let y = r.top() + 296.0 + 2.0 * (h + gap);
        let half = (r.width() - 60.0 - gap) / 2.0;
        let end = Rect::from_min_size(pos2(x, y), vec2(half, h));
        if night_btn(
            ui,
            end,
            t!("Parça bitince", "End of track"),
            self.sleep == Sleep::EndOfTrack,
        ) {
            pick = Some(Sleep::EndOfTrack);
        }
        let other = Rect::from_min_size(pos2(x + half + gap, y), vec2(half, h));
        if on {
            if night_btn(ui, other, t!("Vazgeç", "Cancel"), false) {
                self.sleep = Sleep::Off;
            }
        } else if night_btn(ui, other, t!("Ekranı karart", "Dim the screen"), false) {
            self.open_scene(true);
        }
        if let Some(s) = pick {
            self.sleep = s;
            if self.settings.sleep_dark {
                self.open_scene(true);
            }
        }
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }

    fn sleep_side(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let was = (
            self.settings.sleep_fade,
            self.settings.sleep_air,
            self.settings.sleep_dark,
        );
        let s = &mut self.settings;
        row(ui, t!("Ses yavaşça kısılsın", "Fade the music out"), |ui| {
            for m in [0u32, 2, 5, 10, 20] {
                let name = match m {
                    0 => t!("Hayır", "No").to_owned(),
                    m => tf!("son {} dk", "last {} min", m),
                };
                if widgets::chip(ui, &name, s.sleep_fade == m).clicked() {
                    s.sleep_fade = m;
                }
            }
        });
        switch(
            ui,
            &mut s.sleep_dark,
            t!("Başlayınca ekran kararsın", "Dim the screen when it starts"),
        );
        ui.add_space(12.0);
        self.air_row(ui);
        let s = &mut self.settings;
        row(ui, t!("Müzik susunca fon", "After the music"), |ui| {
            for m in [0u32, 15, 30, 60] {
                let name = match m {
                    0 => t!("o da sussun", "stop it too").to_owned(),
                    m => tf!("{} dk daha", "{} more min", m),
                };
                if widgets::chip(ui, &name, s.sleep_air == m).clicked() {
                    s.sleep_air = m;
                }
            }
        });
        if was != (s.sleep_fade, s.sleep_air, s.sleep_dark) {
            self.save_settings();
        }
        ui.add_space(14.0);
        ui.separator();
        ui.add_space(12.0);
        widgets::hrow(ui, 40.0, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            icons::paint(ui.painter(), Icon::Alarm, r.shrink(3.0), p.text);
            let text = match self.alarm_label() {
                Some(w) => tf!("Uyanma: {}", "Wake up: {}", w),
                None => t!("Sabah müzikle uyan", "Wake up to music").to_owned(),
            };
            ui.label(RichText::new(text).font(theme::bold(14.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::pill(ui, t!("Saati kur", "Set the alarm"), false).clicked() {
                    self.waker.open = true;
                }
            });
        });
        ui.add_space(8.0);
        let text = t!(
            "Zamanlayıcı pencere kapalıyken ve tepsideyken de çalışır.",
            "The timer keeps running with the window closed or in the tray."
        );
        ui.label(RichText::new(text).size(12.5).color(p.faint));
    }
}

/// Başlık ve altında düğmeler
fn row(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(
        RichText::new(name)
            .font(theme::bold(13.0))
            .color(theme::p().secondary),
    );
    ui.add_space(3.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
        add(ui);
    });
    ui.add_space(9.0);
}

fn switch(ui: &mut egui::Ui, v: &mut bool, text: &str) {
    widgets::hrow(ui, 30.0, |ui| switch_in(ui, v, text));
}

fn switch_in(ui: &mut egui::Ui, v: &mut bool, text: &str) {
    widgets::toggle(ui, v);
    ui.add_space(2.0);
    ui.label(RichText::new(text).size(13.5).color(theme::p().text));
}

/// Gece kartının saydam düğmesi
fn night_btn(ui: &mut egui::Ui, b: Rect, name: &str, on: bool) -> bool {
    let resp = ui
        .interact(b, ui.id().with(("night", name)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let a = match (on, resp.hovered()) {
        (true, _) => 70,
        (_, true) => 48,
        _ => 26,
    };
    ui.painter()
        .rect_filled(b, theme::r(4.0, 14.0), theme::film(Color32::WHITE, a));
    ui.painter().text(
        b.center(),
        Align2::CENTER_CENTER,
        name,
        theme::bold(15.0),
        Color32::WHITE,
    );
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_rounds_up() {
        assert_eq!(clock_text(Duration::from_millis(1_499_400)), "25:00");
        assert_eq!(clock_text(Duration::from_millis(59_000)), "0:59");
        assert_eq!(clock_text(Duration::ZERO), "0:00");
        assert_eq!(clock_text(Duration::from_secs(5400)), "1:30:00");
    }
}
