//! Rust, app/playerbar.rs, alt oynatıcı çubuğu — solda çalan parça + kalp, ortada kontroller + ilerleme, sağda araçlar

use super::widgets::{self, one_line};
use super::{App, Repeat, Sleep, View};
use crate::icons::{self, Icon};
use crate::settings::BarViz;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Align, Align2, Frame, Layout, Margin, Rect, RichText, Sense};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

impl App {
    pub(super) fn player_bar(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        egui::TopBottomPanel::bottom("player_bar")
            .exact_height(88.0)
            .frame(
                Frame::none()
                    .fill(p.bar)
                    .inner_margin(Margin::symmetric(16.0, 8.0)),
            )
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let left =
                    Rect::from_min_max(full.min, pos2(full.left() + full.width() * 0.3, full.bottom()));
                let center = Rect::from_min_max(
                    pos2(left.right(), full.top()),
                    pos2(full.left() + full.width() * 0.7, full.bottom()),
                );
                let right = Rect::from_min_max(pos2(center.right(), full.top()), full.max);
                self.bar_left(ui, left);
                self.bar_center(ui, center);
                self.bar_right(ui, right);
            });
    }

    fn bar_left(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let Some(t) = self.current().cloned() else { return };
        let art = Rect::from_min_size(pos2(r.left(), r.center().y - 28.0), vec2(56.0, 56.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 4.0, false);
        let tx = art.right() + 14.0;
        let heart_w = if self.me.is_some() { 36.0 } else { 0.0 };
        let tw = (r.right() - tx - heart_w - 12.0).max(40.0);
        let tg = one_line(ui, t.title(), theme::regular(14.0), p.text, tw);
        let title_w = tg.size().x;
        let title_rect = Rect::from_min_size(pos2(tx, r.center().y - 18.0), tg.size());
        ui.painter().galley(title_rect.min, tg, p.text);
        let ag = one_line(ui, t.artist(), theme::regular(12.0), p.secondary, tw);
        let artist_rect = Rect::from_min_size(pos2(tx, r.center().y + 3.0), ag.size());
        ui.painter().galley(artist_rect.min, ag, p.secondary);
        // sanatçıya tıklayınca sayfası
        if ui
            .interact(artist_rect, ui.id().with("bar_artist"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.open_artist_of(&t);
        }
        if self.me.is_some() {
            let liked = self.liked.contains(&t.id);
            let hr = Rect::from_center_size(
                pos2(tx + title_w.min(tw) + 22.0, r.center().y - 8.0),
                vec2(26.0, 26.0),
            );
            let h = widgets::hit_icon(
                ui,
                hr,
                ui.id().with("bar_heart"),
                Icon::Heart,
                if liked { p.accent } else { p.secondary },
                if liked { p.accent } else { p.text },
            )
            .on_hover_text(if liked {
                t!(
                    "Beğendin · kaldırmak için SoundCloud'da aç",
                    "Liked · open on SoundCloud to unlike"
                )
            } else {
                t!("SoundCloud'da beğen", "Like on SoundCloud")
            });
            if h.clicked() {
                self.open_on_soundcloud(t.permalink_url.clone(), t!("Beğenmek", "like it"));
            }
        }
    }

    fn bar_center(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        // kontroller
        let cy = r.top() + 22.0;
        let cx = r.center().x;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_center_size(pos2(cx, cy), vec2(240.0, 40.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 14.0;
        if icons::button(&mut child, Icon::Shuffle, 32.0, self.shuffle)
            .on_hover_text(t!("Karıştır", "Shuffle"))
            .clicked()
        {
            self.shuffle = !self.shuffle;
            self.save_settings();
        }
        if icons::button(&mut child, Icon::Prev, 32.0, false)
            .on_hover_text(t!("Önceki", "Previous"))
            .clicked()
        {
            self.prev();
        }
        let play_icon = if self.is_playing() {
            Icon::Pause
        } else {
            Icon::Play
        };
        if icons::round_button(&mut child, play_icon, 36.0, p.text, p.bg).clicked() {
            self.toggle();
        }
        if icons::button(&mut child, Icon::Next, 32.0, false)
            .on_hover_text(t!("Sonraki", "Next"))
            .clicked()
        {
            self.next(false);
        }
        let rep_icon = if self.repeat == Repeat::One {
            Icon::RepeatOne
        } else {
            Icon::Repeat
        };
        if icons::button(&mut child, rep_icon, 32.0, self.repeat != Repeat::Off)
            .on_hover_text(t!("Tekrar", "Repeat"))
            .clicked()
        {
            self.repeat = self.repeat.cycle();
            self.save_settings();
        }

        // ilerleme
        let py = r.top() + 58.0;
        let dur = self.current().map(|t| t.duration_ms()).unwrap_or(0);
        let pos = self.pos_ms();
        let bar_w = (r.width() - 120.0).clamp(120.0, 640.0);
        let bar = Rect::from_center_size(pos2(cx, py), vec2(bar_w, 14.0));
        ui.painter().text(
            pos2(bar.left() - 10.0, py),
            Align2::RIGHT_CENTER,
            fmt_time(pos),
            theme::regular(12.0),
            p.secondary,
        );
        ui.painter().text(
            pos2(bar.right() + 10.0, py),
            Align2::LEFT_CENTER,
            fmt_time(dur),
            theme::regular(12.0),
            p.secondary,
        );
        let resp = ui.interact(bar, ui.id().with("progress"), Sense::click_and_drag());
        let line = |a: f32, b: f32| {
            Rect::from_min_max(
                pos2(bar.left() + a * bar.width(), py - 2.0),
                pos2(bar.left() + b * bar.width(), py + 2.0),
            )
        };
        ui.painter().rect_filled(line(0.0, 1.0), 2.0, p.surface_hi);
        if self.loading {
            let lf = self.load_progress.load(Relaxed) as f32 / 1000.0;
            ui.painter().rect_filled(line(0.0, lf), 2.0, p.faint);
        }
        let mut f = if dur > 0 {
            (pos as f32 / dur as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pointer = resp
            .interact_pointer_pos()
            .or(resp.hover_pos())
            .map(|pp| ((pp.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
        if let Some(pf) = pointer {
            if resp.dragged() {
                f = pf;
            }
            if resp.drag_stopped() || resp.clicked() {
                self.seek_frac(pf);
                f = pf;
            }
        }
        let active = resp.hovered() || resp.dragged();
        ui.painter()
            .rect_filled(line(0.0, f), 2.0, if active { p.accent } else { p.text });
        if active {
            ui.painter()
                .circle_filled(pos2(bar.left() + f * bar.width(), py), 6.0, p.text);
        }
        // dalga formu / görselleştirici küçük önizleme: ilerlemenin üstünde ince çizgi
        if let Some((wid, wave)) = &self.wave {
            if Some(*wid) == self.current_id() && resp.hovered() {
                let wr = Rect::from_min_max(pos2(bar.left(), py - 22.0), pos2(bar.right(), py - 6.0));
                let n = (wr.width() / 3.0) as usize;
                for i in 0..n {
                    let a = i * wave.len() / n.max(1);
                    let v = wave.get(a).copied().unwrap_or(0.0);
                    let x = wr.left() + i as f32 * 3.0;
                    let col = if (i as f32 / n as f32) <= f {
                        p.accent
                    } else {
                        p.faint
                    };
                    ui.painter().rect_filled(
                        Rect::from_min_max(
                            pos2(x, wr.bottom() - v * wr.height()),
                            pos2(x + 2.0, wr.bottom()),
                        ),
                        0.0,
                        col,
                    );
                }
            }
        }
    }

    fn bar_right(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(Layout::right_to_left(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 6.0;
        let ui = &mut child;
        if icons::button(ui, Icon::Expand, 30.0, false)
            .on_hover_text(t!("Görselleştirici (tam ekran)", "Visualizer (full view)"))
            .clicked()
        {
            self.open_visualizer();
        }
        // ses
        let vol = ui.add_sized(
            [96.0, 18.0],
            egui::Slider::new(&mut self.volume, 0.0..=1.0)
                .show_value(false)
                .trailing_fill(true),
        );
        if vol.changed() {
            self.muted = false;
            self.apply_volume();
        }
        if vol.drag_stopped() || (vol.changed() && !vol.dragged()) {
            self.save_settings();
        }
        let vol_icon = if self.muted || self.volume == 0.0 {
            Icon::Mute
        } else {
            Icon::Volume
        };
        if icons::button(ui, vol_icon, 30.0, false)
            .on_hover_text(t!("Sessiz", "Mute"))
            .clicked()
        {
            self.muted = !self.muted;
            self.apply_volume();
        }
        if icons::button(ui, Icon::Mini, 30.0, false)
            .on_hover_text(t!("Mini oynatıcı (Ctrl+M)", "Mini player (Ctrl+M)"))
            .clicked()
        {
            self.set_mini(true);
        }
        if icons::button(ui, Icon::Queue, 30.0, self.queue_open)
            .on_hover_text(t!("Sıra (Ctrl+Q)", "Queue (Ctrl+Q)"))
            .clicked()
        {
            self.queue_open = !self.queue_open;
        }
        self.sleep_button(ui);
        if icons::button(ui, Icon::Viz, 30.0, self.page.view == View::Visualizer)
            .on_hover_text(t!("Görselleştirici", "Visualizer"))
            .clicked()
        {
            self.open_visualizer();
        }
        if !self.badge.is_empty() && self.current().is_some() {
            let g = ui
                .painter()
                .layout_no_wrap(self.badge.clone(), theme::bold(11.0), p.secondary);
            let (br, _) = ui.allocate_exact_size(g.size() + vec2(12.0, 6.0), Sense::hover());
            ui.painter()
                .rect_stroke(br, 4.0, egui::Stroke::new(1.0_f32, p.faint));
            ui.painter().galley(br.center() - g.size() / 2.0, g, p.secondary);
        }
        // küçük görselleştirici
        if self.settings.bar_viz != BarViz::Off && self.current().is_some() {
            let (vr, resp) = ui.allocate_exact_size(vec2(90.0, 30.0), Sense::click());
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
            if resp
                .on_hover_text(t!(
                    "Tıkla: görselleştirici türünü değiştir",
                    "Click: change visualizer"
                ))
                .clicked()
            {
                self.settings.bar_viz = match self.settings.bar_viz {
                    BarViz::Spectrum => BarViz::Wave,
                    _ => BarViz::Spectrum,
                };
                self.save_settings();
            }
        }
    }

    pub(super) fn sleep_button(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let active = self.sleep != Sleep::Off;
        let tip = match self.sleep {
            Sleep::Off => t!("Uyku zamanlayıcısı", "Sleep timer").to_owned(),
            Sleep::EndOfTrack => t!("Parça bitince duracak", "Stops when the track ends").to_owned(),
            Sleep::At(t) => {
                let mins = t.saturating_duration_since(Instant::now()).as_secs().div_ceil(60);
                tf!("{} dk sonra duracak", "Stops in {} min", mins)
            }
        };
        let resp = icons::button(ui, Icon::Moon, 30.0, active).on_hover_text(tip);
        let popup = ui.make_persistent_id("sleep_popup");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let mut choice = None;
        egui::popup_above_or_below_widget(
            ui,
            popup,
            &resp,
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
