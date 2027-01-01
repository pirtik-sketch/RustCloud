//! Rust, app/earsui.rs, "Bu çalan ne?" sayfası — büyük dinleme düğmesi, bulunan şarkının kartı ve geçmişi (bkz. ears.rs)

use super::origin::Origin;
use super::pages::{now_unix, Act};
use super::widgets::{self, one_line};
use super::{App, Page, View};
use crate::capture::{self, From};
use crate::ears::{Heard, Stage};
use crate::icons::{self, Icon};
use crate::theme;
use crate::winext;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Stroke};
use std::time::Duration;

impl App {
    pub(super) fn open_ears(&mut self) {
        if self.page.view != View::Ears {
            self.navigate(Page::simple(View::Ears));
        }
    }

    /// Dinlemeye başla ya da bırak
    pub(super) fn hear_now(&mut self) {
        let ctx = self.ctx.clone();
        let from = if self.settings.ears_mic {
            From::Mic
        } else {
            From::Speakers
        };
        self.ears.listen(from, move || ctx.request_repaint());
    }

    /// Her karede: kısayolla dinlerken de ayardaki kaynak kullanılsın; pencere öndeyse sayfası açılsın
    pub(super) fn sync_ears(&mut self) {
        let front = self.was_focused && !self.mini && self.idle.on.is_none();
        let show = {
            let mut s = self.ears.lock();
            s.mic = self.settings.ears_mic;
            std::mem::take(&mut s.show) && front
        };
        if show {
            self.close_now();
            self.open_ears();
        }
        self.ears.lock().seen = front && !self.now.open && self.page.view == View::Ears;
    }

    pub(super) fn ears_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (stage, since, list) = {
            let s = self.ears.lock();
            (s.stage.clone(), s.since, s.list.clone())
        };
        let sa = self.page_scroll("ears");
        let out = sa.show(ui, |ui| {
            ui.set_width(ui.available_width() - theme::SCROLL_GUTTER);
            ui.add_space(24.0);
            let title = t!("Bu çalan ne?", "What's playing?");
            ui.label(RichText::new(title).font(theme::bold(28.0)).color(p.text));
            let text = t!(
                "Videoda, oyunda ya da odada çalan şarkıyı birkaç saniyede bulur.",
                "Names the song in a video, a game or the room in a few seconds."
            );
            ui.label(RichText::new(text).size(14.0).color(p.secondary));
            ui.add_space(18.0);
            if !capture::supported() {
                let text = t!(
                    "Bilgisayarın sesini dinleyebilmem için “parec” gerekiyor (pulseaudio-utils paketi).",
                    "I need “parec” to listen to the computer's sound (the pulseaudio-utils package)."
                );
                ui.label(RichText::new(text).size(14.0).color(p.accent));
                ui.add_space(12.0);
            }
            self.ears_button(ui, &stage, since.map_or(0.0, |t| t.elapsed().as_secs_f32()));
            ui.add_space(18.0);
            let first = list.first().filter(|_| stage == Stage::Found).cloned();
            if let Some(h) = &first {
                self.heard_card(ui, h, acts);
                ui.add_space(22.0);
            }
            let rest = &list[usize::from(first.is_some())..];
            if !rest.is_empty() {
                self.section_head(ui, t!("Bulduklarımız", "Songs we found"), None);
                for h in rest {
                    self.heard_row(ui, h, acts);
                }
            }
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
    }

    /// Yuvarlak düğme; dinlerken halkalar sesle büyür
    fn ears_button(&mut self, ui: &mut egui::Ui, stage: &Stage, secs: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 330.0), Sense::hover());
        let rad = theme::r(4.0, 22.0);
        let (a, b) = (Color32::from_rgb(20, 68, 190), Color32::from_rgb(112, 40, 200));
        widgets::shaded(ui.painter(), r, rad, |x, y| theme::mix(a, b, x * 0.55 + y * 0.45));
        let c = pos2(r.center().x, r.top() + 138.0);
        let hit = Rect::from_center_size(c, vec2(150.0, 150.0));
        let resp = ui
            .interact(hit, ui.id().with("ears_go"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let q = ui.painter().with_clip_rect(r);
        let time = ui.input(|i| i.time) as f32;
        let level = match stage {
            Stage::Listening(l) => Some(*l),
            Stage::Looking => Some(0.25),
            _ => None,
        };
        if let Some(l) = level {
            for k in 0..4 {
                let t = (time * 0.55 + k as f32 * 0.25).fract();
                let size = 76.0 + t * (70.0 + 90.0 * l);
                let fade = (1.0 - t) * (0.25 + 0.5 * l);
                let line = Stroke::new(2.5_f32, theme::film(Color32::WHITE, (255.0 * fade) as u8));
                q.circle_stroke(c, size, line);
            }
            ui.ctx().request_repaint();
        } else {
            q.circle_stroke(c, 92.0, Stroke::new(1.5_f32, theme::film(Color32::WHITE, 60)));
            q.circle_stroke(c, 112.0, Stroke::new(1.0_f32, theme::film(Color32::WHITE, 30)));
        }
        let grow = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        let size = 74.0 + 3.0 * grow + level.unwrap_or(0.0) * 6.0;
        q.circle_filled(c + vec2(0.0, 5.0), size, Color32::from_black_alpha(50));
        q.circle_filled(c, size, Color32::WHITE);
        let ink = theme::mix(a, b, 0.55);
        match level {
            // dinlerken: beş çubuk
            Some(l) => {
                for k in 0..5 {
                    let wave = (time * 9.0 + k as f32 * 1.3).sin() * 0.5 + 0.5;
                    let h = 10.0 + (12.0 + 34.0 * l) * wave;
                    let x = c.x + (k as f32 - 2.0) * 14.0;
                    let bar = Rect::from_center_size(pos2(x, c.y), vec2(7.0, h));
                    q.rect_filled(bar, 3.5, ink);
                }
            }
            None => icons::paint(&q, Icon::Hear, Rect::from_center_size(c, vec2(62.0, 62.0)), ink),
        }
        // halkalar yazıya gelmeden sönsün
        let (fade, shade) = (pos2(r.left(), r.top() + 206.0), r.height());
        let low = Rect::from_min_max(fade, r.max);
        widgets::shaded(&q, low, rad, |x, y| {
            let at = (low.top() - r.top() + y * low.height()) / shade;
            let c = theme::mix(a, b, x * 0.55 + at * 0.45);
            theme::film(c, ((y * 3.4).min(1.0) * 255.0) as u8)
        });
        let (big, small) = match stage {
            Stage::Idle | Stage::Found => (
                t!("Dinlemek için dokun", "Tap to listen").to_owned(),
                t!(
                    "RustCloud çalıyorsa o sırada susar",
                    "RustCloud pauses while it listens"
                )
                .to_owned(),
            ),
            Stage::Listening(_) => (
                t!("Dinliyorum…", "Listening…").to_owned(),
                tf!("{:.0} sn · durdurmak için dokun", "{:.0} s · tap to stop", secs),
            ),
            Stage::Looking => (
                t!("Buldum!", "Got it!").to_owned(),
                t!("SoundCloud'da arıyorum…", "Looking it up on SoundCloud…").to_owned(),
            ),
            Stage::Unknown => (
                t!("Bunu tanıyamadım", "I don't know this one").to_owned(),
                t!(
                    "Biraz daha ilerisinde yeniden dene",
                    "Try again a little later in the song"
                )
                .to_owned(),
            ),
            Stage::Silent => (
                t!("Ses duymuyorum", "I can't hear anything").to_owned(),
                t!(
                    "Şarkı çalarken yeniden dene",
                    "Try again while the song is playing"
                )
                .to_owned(),
            ),
            Stage::Failed(e) => (t!("Olmadı", "That didn't work").to_owned(), e.clone()),
        };
        let w = r.width() - 60.0;
        for (y, text, font, color) in [
            (246.0, big, theme::bold(20.0), Color32::WHITE),
            (
                274.0,
                small,
                theme::regular(13.5),
                theme::film(Color32::WHITE, 205),
            ),
        ] {
            let g = one_line(ui, &text, font, color, w);
            q.galley(pos2(c.x - g.size().x / 2.0, r.top() + y), g, color);
        }
        if resp.clicked() {
            self.hear_now();
        }
        // nereden dinlensin
        let mut x = r.left() + 18.0;
        for (mic, icon, name) in [
            (false, Icon::Speaker, t!("Bilgisayar", "Computer")),
            (true, Icon::Mic, t!("Mikrofon", "Microphone")),
        ] {
            let g = ui
                .painter()
                .layout_no_wrap(name.to_owned(), theme::bold(13.0), Color32::WHITE);
            let b = Rect::from_min_size(pos2(x, r.top() + 16.0), vec2(g.size().x + 46.0, 32.0));
            x = b.right() + 8.0;
            let on = self.settings.ears_mic == mic;
            let resp = ui
                .interact(b, ui.id().with(("ears_from", mic)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let a = match (on, resp.hovered()) {
                (true, _) => 70,
                (_, true) => 40,
                _ => 20,
            };
            ui.painter().rect_filled(b, 16.0, theme::film(Color32::WHITE, a));
            let at = Rect::from_center_size(pos2(b.left() + 18.0, b.center().y), vec2(14.0, 14.0));
            icons::paint(ui.painter(), icon, at, Color32::WHITE);
            ui.painter().galley(
                pos2(b.left() + 31.0, b.center().y - g.size().y / 2.0),
                g,
                Color32::WHITE,
            );
            if resp.clicked() && !on {
                self.settings.ears_mic = mic;
                self.save_settings();
            }
        }
        if winext::SUPPORTED {
            let key = winext::hotkey_name(self.settings.hotkey_base, "S");
            let text = match self.settings.hotkeys {
                true => tf!("Her yerden: {}", "Anywhere: {}", key),
                false => tf!("{} için kısayolları aç", "Turn on shortcuts for {}", key),
            };
            let g = one_line(
                ui,
                &text,
                theme::regular(12.5),
                theme::film(Color32::WHITE, 190),
                r.width() * 0.45,
            );
            let at = pos2(r.right() - 18.0 - g.size().x, r.top() + 24.0);
            let hit = Rect::from_min_size(at, g.size());
            q.galley(at, g, Color32::WHITE);
            if !self.settings.hotkeys
                && ui
                    .interact(hit, ui.id().with("ears_keys"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            {
                self.settings.hotkeys = true;
                self.save_settings();
            }
        }
    }

    /// Son bulunan
    fn heard_card(&mut self, ui: &mut egui::Ui, h: &Heard, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 168.0), Sense::hover());
        ui.painter().rect_filled(r, theme::r(4.0, 20.0), p.card);
        let art = Rect::from_min_size(r.min + vec2(18.0, 18.0), vec2(132.0, 132.0));
        widgets::shadow(ui.painter(), art, 12.0, 24.0, 110);
        let tex = h.song.cover.as_deref().and_then(|u| self.art_tex(u));
        let own = h.track.as_ref().and_then(|t| t.art_url("t300x300"));
        let tex = tex.or_else(|| own.and_then(|u| self.art_tex(&u)));
        widgets::art(ui, art, tex, h.at as u64, 12.0, false);
        let x = art.right() + 24.0;
        let w = r.right() - x - 20.0;
        let more = [h.song.album.as_str(), h.song.year.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        for (dy, text, font, c) in [
            (20.0, h.song.title.as_str(), theme::bold(22.0), p.text),
            (50.0, h.song.artist.as_str(), theme::regular(16.0), p.secondary),
            (74.0, more.as_str(), theme::regular(13.0), p.faint),
        ] {
            let g = one_line(ui, text, font, c, w);
            ui.painter().galley(pos2(x, r.top() + dy), g, c);
        }
        let row = Rect::from_min_size(pos2(x, r.bottom() - 52.0), vec2(w, 34.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("heard_card")
                .max_rect(row)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let ui = &mut child;
        ui.spacing_mut().item_spacing.x = 8.0;
        match &h.track {
            Some(t) => {
                if widgets::accent_button(ui, t!("SoundCloud'da çal", "Play on SoundCloud")).clicked() {
                    self.play_heard(h);
                }
                let liked = self.is_liked(t.id);
                let name = if liked {
                    t!("Beğendin", "Liked")
                } else {
                    t!("Beğen", "Like")
                };
                if widgets::pill(ui, name, liked).clicked() {
                    acts.push(Act::Like(t.clone()));
                }
                if widgets::pill(ui, t!("Listeme ekle", "Add to a playlist"), false).clicked() {
                    acts.push(Act::Pick(t.clone()));
                }
            }
            None => {
                if widgets::accent_button(ui, t!("SoundCloud'da ara", "Search SoundCloud")).clicked() {
                    acts.push(Act::Search(format!("{} {}", h.song.artist, h.song.title)));
                }
            }
        }
        if widgets::pill(ui, t!("Adını kopyala", "Copy the name"), false).clicked() {
            acts.push(Act::Copy(format!("{} - {}", h.song.artist, h.song.title)));
        }
    }

    fn play_heard(&mut self, h: &Heard) {
        if let Some(t) = &h.track {
            let from = Origin::named(t!("Bu çalan ne?", "What's playing?"));
            self.play_list_from(vec![t.clone()], 0, Some(from));
        }
    }

    fn heard_row(&mut self, ui: &mut egui::Ui, h: &Heard, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let hov = ui.rect_contains_pointer(r);
        if hov {
            ui.painter().rect_filled(r, theme::r(0.0, 10.0), p.surface);
        }
        let art = Rect::from_min_size(r.min + vec2(8.0, 7.0), vec2(44.0, 44.0));
        let own = h.track.as_ref().and_then(|t| t.art_url("t67x67"));
        let url = h.song.cover.clone().or(own);
        let tex = url.and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, h.at as u64, 2.0, false);
        if hov {
            let rad = widgets::art_radius(art, 2.0);
            ui.painter().rect_filled(art, rad, Color32::from_black_alpha(110));
            let icon = if h.track.is_some() {
                Icon::Play
            } else {
                Icon::Search
            };
            icons::paint(ui.painter(), icon, art.shrink(14.5), Color32::WHITE);
        }
        let x = art.right() + 14.0;
        let w = r.right() - x - 170.0;
        let g = one_line(ui, &h.song.title, theme::bold(14.0), p.text, w);
        ui.painter().galley(pos2(x, r.top() + 11.0), g, p.text);
        let g = one_line(ui, &h.song.artist, theme::regular(12.5), p.secondary, w);
        ui.painter().galley(pos2(x, r.top() + 31.0), g, p.secondary);
        let right = if hov { 44.0 } else { 12.0 };
        ui.painter().text(
            pos2(r.right() - right, r.center().y),
            Align2::RIGHT_CENTER,
            super::pages::ago_text(now_unix() - h.at),
            theme::regular(12.5),
            p.secondary,
        );
        if hov {
            let at = Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), vec2(26.0, 26.0));
            let b = widgets::hit_icon(
                ui,
                at,
                ui.id().with(("heard_x", h.at)),
                Icon::Close,
                p.secondary,
                p.accent,
            )
            .on_hover_text(t!("Listeden sil", "Remove from the list"));
            if b.clicked() {
                self.ears.forget(h.at);
                return;
            }
        }
        if let Some(t) = h.track.clone() {
            resp.context_menu(|ui| self.track_menu(ui, &t, None, acts));
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            match &h.track {
                Some(_) => self.play_heard(h),
                None => acts.push(Act::Search(format!("{} {}", h.song.artist, h.song.title))),
            }
        }
        ui.ctx().request_repaint_after(Duration::from_secs(60));
    }
}
