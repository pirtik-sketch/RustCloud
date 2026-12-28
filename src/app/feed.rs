//! Rust, app/feed.rs, Akış — takip edilenlerin paylaşımları, dalga formlu kartlar, sağda kitaplık sütunu.
//! Hesap bağlıysa SoundCloud akışı; değilse (ya da istenirse) uygulamada takip edilenlerin son parçaları.

use super::pages::Act;
use super::{widgets, App};
use crate::theme;
use eframe::egui::{self, vec2, RichText, Sense};

impl App {
    pub(super) fn feed(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let sa = self.page_scroll("feed_scroll");
        let mut near_end = false;
        let mut switch = None;
        let out = sa.show(ui, |ui| {
            ui.add_space(28.0);
            self.two_columns(ui, acts, |s, ui, acts| {
                let p = theme::p();
                let local = s.page.feed_local || s.me.is_none();
                widgets::hrow(ui, 32.0, |ui| {
                    ui.label(
                        RichText::new(t!(
                            "Takip ettiklerinin son paylaşımları",
                            "The latest from the artists you follow"
                        ))
                        .size(16.0)
                        .color(p.secondary),
                    );
                    if s.me.is_some() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::chip(ui, t!("Uygulamada takip", "Followed in the app"), local)
                                .clicked()
                            {
                                switch = Some(true);
                            }
                            if widgets::chip(ui, "SoundCloud", !local).clicked() {
                                switch = Some(false);
                            }
                        });
                    }
                });
                ui.add_space(18.0);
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
                    s.feed_empty(ui, local, acts);
                } else if ui.is_rect_visible(end.expand(600.0)) {
                    near_end = true;
                }
            });
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
        if let Some(local) = switch.filter(|l| *l != self.page.feed_local) {
            self.page.feed_local = local;
            self.load_feed();
        } else if near_end {
            self.load_more();
        }
    }

    /// Akış boşken: nasıl dolacağı + dinlenen sanatçılardan takip önerisi
    fn feed_empty(&mut self, ui: &mut egui::Ui, local: bool, acts: &mut Vec<Act>) {
        let p = theme::p();
        ui.label(
            RichText::new(if local {
                t!(
                    "Bir sanatçıyı takip et, yeni parçaları buraya düşsün. Hesap gerekmez.",
                    "Follow an artist and their new tracks land here. No account needed."
                )
            } else {
                t!(
                    "Akışında henüz bir şey yok. Birkaç sanatçı takip et.",
                    "Nothing in your feed yet. Follow some artists."
                )
            })
            .size(15.0)
            .color(p.text),
        );
        let mut seen = std::collections::HashSet::new();
        let sugg: Vec<crate::local::Artist> = self
            .history
            .iter()
            .chain(self.likes.iter())
            .chain(self.home_related.iter())
            .filter_map(crate::local::Artist::of)
            .filter(|a| !self.is_following(a.id) && seen.insert(a.id))
            .take(6)
            .collect();
        if sugg.is_empty() {
            return;
        }
        ui.add_space(22.0);
        ui.label(
            RichText::new(t!("Dinlediğin sanatçılar", "Artists you've played"))
                .font(theme::bold(18.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        for a in sugg {
            let mut e = super::personal::artist_entry(&a);
            e.subtitle.clear();
            self.side_entry(ui, &e, acts);
        }
    }
}
