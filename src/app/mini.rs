//! Rust, app/mini.rs, mini oynatıcı — küçük, her zaman üstte; arkada hafif spektrum

use super::widgets;
use super::App;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Frame, Layout, Margin, Rect, Sense};

impl App {
    pub(super) fn mini_view(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let info = self.current().map(|t| {
            (
                t.id,
                t.title().to_owned(),
                t.artist().to_owned(),
                t.art_url("t67x67"),
                t.duration_ms(),
            )
        });
        let tex = info
            .as_ref()
            .and_then(|i| i.3.clone())
            .and_then(|u| self.art_tex(&u));
        egui::CentralPanel::default()
            .frame(Frame::none().fill(p.bar).inner_margin(Margin::same(10.0)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                // arkada soluk spektrum
                if self.is_playing() {
                    let bands = self.viz_bands.clone();
                    widgets::draw_spectrum(
                        ui.painter(),
                        full.expand(10.0),
                        &bands,
                        p.accent.gamma_multiply(0.18),
                        2.0,
                    );
                }
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                    widgets::art(ui, r, tex, info.as_ref().map_or(0, |i| i.0), 6.0, false);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.set_max_width((ui.available_width() - 192.0).max(60.0));
                        ui.add_space(10.0);
                        let (title, artist) = info
                            .as_ref()
                            .map(|i| (i.1.clone(), i.2.clone()))
                            .unwrap_or_else(|| {
                                (
                                    t!("Çalan bir şey yok", "Nothing playing").to_owned(),
                                    String::new(),
                                )
                            });
                        let hov = ui.rect_contains_pointer(full);
                        for (text, h, font, c) in [
                            (title, 20.0, theme::bold(14.0), p.text),
                            (artist, 18.0, theme::regular(12.0), p.secondary),
                        ] {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
                            widgets::sliding(ui, r.min, &text, font, c, r.width(), hov);
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if icons::button(ui, Icon::Expand, 28.0, false)
                            .on_hover_text(t!("Tam pencere (Ctrl+M)", "Full window (Ctrl+M)"))
                            .clicked()
                        {
                            self.set_mini(false);
                        }
                        if icons::button(ui, Icon::Pill, 28.0, false)
                            .on_hover_text(t!("Köşe hapı (Ctrl+Shift+M)", "Corner pill (Ctrl+Shift+M)"))
                            .clicked()
                        {
                            self.set_pill(true);
                        }
                        if icons::button(ui, Icon::Next, 30.0, false).clicked() {
                            self.next(false);
                        }
                        let play_icon = if self.is_playing() {
                            Icon::Pause
                        } else {
                            Icon::Play
                        };
                        if icons::round_button(ui, play_icon, 36.0, p.text, p.bg).clicked() {
                            self.toggle();
                        }
                        if icons::button(ui, Icon::Prev, 30.0, false).clicked() {
                            self.prev();
                        }
                    });
                });
                // en altta ince ilerleme çizgisi
                let dur = info.as_ref().map_or(0, |i| i.4);
                let f = if dur > 0 {
                    (self.pos_ms() as f32 / dur as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let y = full.bottom() + 7.0;
                let bar = Rect::from_min_max(pos2(full.left() - 10.0, y), pos2(full.right() + 10.0, y + 3.0));
                ui.painter().rect_filled(bar, 0.0, p.surface_hi);
                ui.painter().rect_filled(
                    Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * f, bar.bottom())),
                    0.0,
                    p.accent,
                );
            });
    }
}
