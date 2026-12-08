//! Rust, app/feed.rs, Akış — takip edilenlerin paylaşımları, dalga formlu kartlar, sağda kitaplık sütunu

use super::pages::Act;
use super::App;
use crate::theme;
use eframe::egui::{self, vec2, RichText, Sense};

impl App {
    pub(super) fn feed(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let mut sa = egui::ScrollArea::vertical()
            .id_salt("feed_scroll")
            .auto_shrink(false);
        if std::mem::take(&mut self.scroll_reset) {
            sa = sa.vertical_scroll_offset(0.0);
        }
        let mut near_end = false;
        sa.show(ui, |ui| {
            ui.add_space(28.0);
            self.two_columns(ui, acts, |s, ui, acts| {
                let p = theme::p();
                ui.label(
                    RichText::new(t!(
                        "Takip ettiklerinin son paylaşımları:",
                        "Hear the latest posts from the people you're following:"
                    ))
                    .size(16.0)
                    .color(p.secondary),
                );
                ui.add_space(18.0);
                if s.me.is_none() {
                    ui.label(
                        RichText::new(t!("Akışı görmek için giriş yap.", "Sign in to see your feed."))
                            .color(p.secondary),
                    );
                    return;
                }
                let list = s.page.tracks.clone();
                for i in 0..list.len() {
                    s.sound_card(ui, &list, i, true, acts);
                    ui.add_space(26.0);
                }
                let (end, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                if s.searching {
                    ui.put(
                        egui::Rect::from_center_size(end.center(), vec2(24.0, 24.0)),
                        egui::Spinner::new(),
                    );
                } else if list.is_empty() {
                    ui.label(
                        RichText::new(t!(
                            "Akışında henüz bir şey yok. Birkaç sanatçı takip et.",
                            "Nothing in your feed yet. Follow some artists."
                        ))
                        .color(p.secondary),
                    );
                } else if ui.is_rect_visible(end.expand(600.0)) {
                    near_end = true;
                }
            });
            ui.add_space(40.0);
        });
        if near_end {
            self.load_more();
        }
    }
}
