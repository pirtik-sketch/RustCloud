//! Rust, app/playerbar.rs, soundcloud.com tarzı alt çubuk — solda kontroller, ortada süre + ilerleme,
//! sağda ses, çalan parça (kapak, sanatçı, başlık, kalp, takip, sıra) ve araçlar

use super::header::CONTENT_MAX;
use super::widgets::{self, one_line};
use super::{App, Repeat, Sleep, View};
use crate::icons::{self, Icon};
use crate::settings::BarViz;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Align, Align2, Frame, Layout, Rect, RichText, Sense};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

pub(super) const BAR_H: f32 = 52.0;

impl App {
    pub(super) fn player_bar(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        egui::TopBottomPanel::bottom("player_bar")
            .exact_height(BAR_H)
            .show_separator_line(false)
            .frame(Frame::none().fill(p.bar))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui.painter().line_segment(
                    [full.left_top(), full.right_top()],
                    egui::Stroke::new(1.0_f32, p.outline),
                );
                let w = full.width().min(CONTENT_MAX);
                let r = Rect::from_center_size(full.center(), vec2(w - 32.0, full.height()));
                let controls = Rect::from_min_size(r.min, vec2(176.0, r.height()));
                let info_w = (r.width() * 0.30).clamp(240.0, 380.0);
                let tools_w = 190.0
                    + if self.settings.bar_viz != BarViz::Off && self.current().is_some() {
                        70.0
                    } else {
                        0.0
                    };
                let tools = Rect::from_min_max(pos2(r.right() - tools_w, r.top()), r.max);
                let info = Rect::from_min_max(
                    pos2(tools.left() - info_w, r.top()),
                    pos2(tools.left() - 8.0, r.bottom()),
                );
                let progress = Rect::from_min_max(
                    pos2(controls.right() + 8.0, r.top()),
                    pos2(info.left() - 20.0, r.bottom()),
                );
                self.bar_controls(ui, controls);
                self.bar_progress(ui, progress);
                self.bar_info(ui, info);
                self.bar_tools(ui, tools);
            });
    }

    fn bar_controls(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 4.0;
        let ui = &mut child;
        if icons::button(ui, Icon::Prev, 30.0, false)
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
        if icons::button_colored(ui, play_icon, 34.0, p.text, p.accent)
            .on_hover_text(t!("Oynat/duraklat (Boşluk)", "Play/pause (Space)"))
            .clicked()
        {
            self.toggle();
        }
        if icons::button(ui, Icon::Next, 30.0, false)
            .on_hover_text(t!("Sonraki", "Next"))
            .clicked()
        {
            self.next(false);
        }
        if icons::button(ui, Icon::Shuffle, 30.0, self.shuffle)
            .on_hover_text(t!("Karıştır", "Shuffle"))
            .clicked()
        {
            self.shuffle = !self.shuffle;
            self.save_settings();
        }
        let rep_icon = if self.repeat == Repeat::One {
            Icon::RepeatOne
        } else {
            Icon::Repeat
        };
        if icons::button(ui, rep_icon, 30.0, self.repeat != Repeat::Off)
            .on_hover_text(t!("Tekrar", "Repeat"))
            .clicked()
        {
            self.repeat = self.repeat.cycle();
            self.save_settings();
        }
    }

    fn bar_progress(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let cy = r.center().y;
        let dur = self.current().map(|t| t.duration_ms()).unwrap_or(0);
        let pos = self.pos_ms();
        ui.painter().text(
            pos2(r.left() + 40.0, cy),
            Align2::RIGHT_CENTER,
            fmt_time(pos),
            theme::regular(12.0),
            p.accent,
        );
        ui.painter().text(
            pos2(r.right() - 40.0, cy),
            Align2::LEFT_CENTER,
            fmt_time(dur),
            theme::regular(12.0),
            p.text,
        );
        let bar = Rect::from_min_max(pos2(r.left() + 52.0, cy - 8.0), pos2(r.right() - 52.0, cy + 8.0));
        if bar.width() < 20.0 {
            return;
        }
        let resp = ui
            .interact(bar, ui.id().with("progress"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let line = |a: f32, b: f32| {
            Rect::from_min_max(
                pos2(bar.left() + a * bar.width(), cy - 1.0),
                pos2(bar.left() + b * bar.width(), cy + 1.0),
            )
        };
        ui.painter().rect_filled(line(0.0, 1.0), 0.0, p.outline);
        if self.loading {
            let lf = self.load_progress.load(Relaxed) as f32 / 1000.0;
            ui.painter().rect_filled(line(0.0, lf), 0.0, p.faint);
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
            if resp.hovered() && dur > 0 {
                let hx = bar.left() + pf * bar.width();
                let g = ui.painter().layout_no_wrap(
                    fmt_time((pf * dur as f32) as u64),
                    theme::regular(11.0),
                    p.text,
                );
                let tr = Rect::from_center_size(pos2(hx, bar.top() - 10.0), g.size() + vec2(8.0, 4.0));
                ui.painter().rect_filled(tr, 2.0, p.surface_hi);
                ui.painter().galley(tr.center() - g.size() / 2.0, g, p.text);
            }
        }
        ui.painter().rect_filled(line(0.0, f), 0.0, p.accent);
        if resp.hovered() || resp.dragged() || self.current().is_some() {
            ui.painter().circle_filled(
                pos2(bar.left() + f * bar.width(), cy),
                if resp.hovered() || resp.dragged() {
                    5.0
                } else {
                    3.5
                },
                p.accent,
            );
        }
    }

    fn bar_info(&mut self, ui: &mut egui::Ui, r: Rect) {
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
        let art = Rect::from_min_size(pos2(r.left(), r.center().y - 15.0), vec2(30.0, 30.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 0.0, false);
        let tx = art.right() + 10.0;
        let icons_w = 78.0;
        let tw = (r.right() - tx - icons_w).max(40.0);
        let ag = one_line(ui, t.artist(), theme::regular(11.0), p.secondary, tw);
        let artist_rect = Rect::from_min_size(pos2(tx, r.center().y - 15.0), ag.size());
        ui.painter().galley(artist_rect.min, ag, p.secondary);
        if ui
            .interact(artist_rect, ui.id().with("bar_artist"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.open_artist_of(&t);
        }
        let tg = one_line(ui, t.title(), theme::regular(12.0), p.text, tw);
        let title_rect = Rect::from_min_size(pos2(tx, r.center().y + 1.0), tg.size());
        ui.painter().galley(title_rect.min, tg, p.text);
        if ui
            .interact(title_rect, ui.id().with("bar_title"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Parça sayfası ve yorumlar", "Track page and comments"))
            .clicked()
        {
            self.open_track(t.clone());
        }
        // kalp, takip, sıra
        let mut x = r.right() - icons_w + 4.0;
        let liked = self.liked.contains(&t.id);
        let h = widgets::hit_icon(
            ui,
            Rect::from_center_size(pos2(x + 11.0, r.center().y), vec2(24.0, 24.0)),
            ui.id().with("bar_heart"),
            Icon::Heart,
            if liked { p.accent } else { p.text },
            p.accent,
        )
        .on_hover_text(if liked {
            t!("Beğendin · SoundCloud'da aç", "Liked · open on SoundCloud")
        } else {
            t!("SoundCloud'da beğen", "Like on SoundCloud")
        });
        if h.clicked() {
            self.open_on_soundcloud(t.permalink_url.clone(), t!("Beğenmek", "like it"));
        }
        x += 26.0;
        let follows = t.artist_id().is_some_and(|id| self.following.contains(&id));
        let f = widgets::hit_icon(
            ui,
            Rect::from_center_size(pos2(x + 11.0, r.center().y), vec2(24.0, 24.0)),
            ui.id().with("bar_follow"),
            Icon::Person,
            if follows { p.accent } else { p.text },
            p.accent,
        )
        .on_hover_text(if follows {
            t!("Takiptesin · SoundCloud'da aç", "Following · open on SoundCloud")
        } else {
            t!(
                "Sanatçıyı SoundCloud'da takip et",
                "Follow the artist on SoundCloud"
            )
        });
        if f.clicked() {
            self.open_on_soundcloud(t.artist_url(), t!("Takip etmek", "follow"));
        }
        x += 26.0;
        let q = widgets::hit_icon(
            ui,
            Rect::from_center_size(pos2(x + 11.0, r.center().y), vec2(24.0, 24.0)),
            ui.id().with("bar_queue"),
            Icon::Queue,
            if self.queue_open { p.accent } else { p.text },
            p.accent,
        )
        .on_hover_text(t!("Sıradaki (Ctrl+Q)", "Next up (Ctrl+Q)"));
        if q.clicked() {
            self.queue_open = !self.queue_open;
        }
    }

    fn bar_tools(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(Layout::right_to_left(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 2.0;
        let ui = &mut child;
        if icons::button(ui, Icon::Mini, 28.0, false)
            .on_hover_text(t!("Mini oynatıcı (Ctrl+M)", "Mini player (Ctrl+M)"))
            .clicked()
        {
            self.set_mini(true);
        }
        if icons::button(ui, Icon::Viz, 28.0, self.page.view == View::Visualizer)
            .on_hover_text(t!("Görselleştirici", "Visualizer"))
            .clicked()
        {
            self.open_visualizer();
        }
        self.sleep_button(ui);
        self.speed_button(ui);
        self.volume_button(ui);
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

    /// Çalma hızı: "1x" yazısı; tıklayınca hazır hızlar
    fn speed_button(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let v = self.settings.speed;
        let text = if (v - v.round()).abs() < 0.001 {
            format!("{v:.0}x")
        } else {
            format!("{v}x")
        };
        let active = (v - 1.0).abs() > 0.001 || self.settings.reverb > 0.0 || self.settings.pan8d;
        let g = ui.painter().layout_no_wrap(
            text,
            theme::bold(11.0),
            if active { p.accent } else { p.secondary },
        );
        let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 10.0, 28.0), Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(r.shrink2(vec2(0.0, 4.0)), 3.0, p.surface_hi);
        }
        ui.painter().galley(r.center() - g.size() / 2.0, g, p.text);
        let resp = resp.on_hover_text(t!("Hız ve efektler", "Speed and effects"));
        let popup = ui.make_persistent_id("speed_popup");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let mut choice = None;
        let mut preset = None;
        let mut keep_pitch = self.settings.keep_pitch;
        let mut pan = self.settings.pan8d;
        let now = self.fx_preset_now();
        egui::popup_above_or_below_widget(
            ui,
            popup,
            &resp,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(190.0);
                ui.label(
                    RichText::new(t!("Efektler", "Effects"))
                        .size(12.0)
                        .color(p.secondary),
                );
                for (k, name) in [
                    (0u8, t!("Normal", "Normal")),
                    (1, "Slowed + reverb"),
                    (2, "Nightcore"),
                    (3, "8D"),
                ] {
                    if ui.selectable_label(now == Some(k), name).clicked() {
                        preset = Some(k);
                    }
                }
                ui.separator();
                ui.label(
                    RichText::new(t!("Çalma hızı", "Playback speed"))
                        .size(12.0)
                        .color(p.secondary),
                );
                ui.horizontal_wrapped(|ui| {
                    for sp in [0.75f32, 0.85, 1.0, 1.1, 1.25, 1.5] {
                        if ui
                            .selectable_label((v - sp).abs() < 0.001, format!("{sp}x"))
                            .clicked()
                        {
                            choice = Some(sp);
                        }
                    }
                });
                ui.checkbox(&mut keep_pitch, t!("Tonu koru", "Keep pitch"));
                ui.checkbox(&mut pan, t!("8D ses", "8D audio"));
            },
        );
        if let Some(k) = preset {
            self.fx_preset(k);
        }
        if let Some(sp) = choice {
            self.set_speed(sp);
        }
        if keep_pitch != self.settings.keep_pitch || pan != self.settings.pan8d {
            self.settings.keep_pitch = keep_pitch;
            self.settings.pan8d = pan;
            self.apply_fx();
            self.save_settings();
        }
    }

    /// Ses: ikona tıkla sessiz; üstüne gelince yukarıda dikey kaydırıcı açılır (SoundCloud gibi)
    fn volume_button(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let icon = if self.muted || self.volume == 0.0 {
            Icon::Mute
        } else {
            Icon::Volume
        };
        let resp = icons::button(ui, icon, 28.0, false);
        let id = ui.make_persistent_id("vol_pop");
        let pop_rect = Rect::from_center_size(
            pos2(resp.rect.center().x, resp.rect.top() - 70.0),
            vec2(36.0, 130.0),
        );
        let open_before: bool = ui.data(|d| d.get_temp(id).unwrap_or(false));
        let pointer_in = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|hp| pop_rect.expand(6.0).contains(hp) || resp.rect.expand(4.0).contains(hp));
        let dragging = ui.input(|i| i.pointer.any_down());
        let open = resp.hovered() || (open_before && (pointer_in || dragging));
        ui.data_mut(|d| d.insert_temp(id, open));
        if resp.clicked() {
            self.muted = !self.muted;
            self.apply_volume();
        }
        if !open {
            return;
        }
        egui::Area::new(id.with("area"))
            .fixed_pos(pop_rect.min)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                Frame::none()
                    .fill(p.surface)
                    .stroke(egui::Stroke::new(1.0_f32, p.outline))
                    .rounding(3.0)
                    .inner_margin(egui::Margin::symmetric(8.0, 10.0))
                    .show(ui, |ui| {
                        ui.spacing_mut().slider_width = 104.0;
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
        let resp = icons::button(ui, Icon::Moon, 28.0, active).on_hover_text(tip);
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
