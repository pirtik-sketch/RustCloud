//! Rust, app/home.rs, Ana Sayfa — soundcloud.com düzeni: solda raflar, sağda beğeniler/takip/geçmiş sütunu

use super::pages::Act;
use super::widgets;
use super::{App, LibTab, QUICK_TAGS};
use crate::sc::{Entry, Track};
use crate::theme;
use eframe::egui::{self, vec2, Align2, Color32, Rect, RichText, Sense};

pub(super) const CARD: f32 = 172.0;
pub(super) const SIDE_W: f32 = 300.0;
pub(super) const SIDE_GAP: f32 = 40.0;

impl App {
    pub(super) fn home(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let mut sa = egui::ScrollArea::vertical()
            .id_salt("home_scroll")
            .auto_shrink(false);
        if std::mem::take(&mut self.scroll_reset) {
            sa = sa.vertical_scroll_offset(0.0);
        }
        sa.show(ui, |ui| {
            ui.add_space(28.0);
            self.two_columns(ui, acts, |s, ui, acts| s.home_main(ui, acts));
            ui.add_space(40.0);
        });
    }

    /// Ana içerik + (yer varsa) ana sayfanın sağ sütunu
    pub(super) fn two_columns(
        &mut self,
        ui: &mut egui::Ui,
        acts: &mut Vec<Act>,
        main: impl FnOnce(&mut Self, &mut egui::Ui, &mut Vec<Act>),
    ) {
        self.columns(ui, acts, main, |s, ui, acts| s.right_column(ui, acts));
    }

    /// Genel iki sütun: dar pencerede sağ sütun gizlenir
    pub(super) fn columns(
        &mut self,
        ui: &mut egui::Ui,
        acts: &mut Vec<Act>,
        main: impl FnOnce(&mut Self, &mut egui::Ui, &mut Vec<Act>),
        side: impl FnOnce(&mut Self, &mut egui::Ui, &mut Vec<Act>),
    ) {
        let w = ui.available_width();
        let show_side = w > 980.0;
        let main_w = if show_side { w - SIDE_W - SIDE_GAP } else { w };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.set_width(main_w);
                main(self, ui, acts);
            });
            if show_side {
                ui.add_space(SIDE_GAP);
                ui.vertical(|ui| {
                    ui.set_width(SIDE_W);
                    side(self, ui, acts);
                });
            }
        });
    }

    fn home_main(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let card = vec2(CARD, CARD + 50.0);
        let empty = self.me.is_none() && self.history.is_empty();
        if empty {
            self.home_hero(ui, acts);
        }

        if !self.home_related.is_empty() {
            self.section_head(ui, t!("Beğendiklerine benzer", "More of what you like"), None);
            let list = self.home_related.clone();
            self.carousel(ui, "rel", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }
        if !self.history.is_empty() {
            if self.section_head(
                ui,
                t!("Son çalınanlar", "Recently played"),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::History));
            }
            let list: Vec<Track> = self.history.iter().take(20).cloned().collect();
            self.carousel(ui, "hist", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }
        if !self.likes_preview.is_empty() {
            if self.section_head(
                ui,
                t!("Beğenilerin", "Your likes"),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::Likes));
            }
            let list: Vec<Track> = self.likes_preview.iter().take(20).cloned().collect();
            self.carousel(ui, "likes", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }
        if !self.lib_playlists.is_empty() {
            if self.section_head(
                ui,
                t!("Playlist'lerin", "Your playlists"),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::Playlists));
            }
            let list: Vec<Entry> = self.lib_playlists.clone();
            self.carousel(ui, "pls", card, list.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &list[i], acts)
            });
        }
        if !self.locals.is_empty() {
            if self.section_head(
                ui,
                t!("Yerel listelerin", "Your local playlists"),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::Local));
            }
            let ids: Vec<u64> = self.locals.iter().map(|l| l.id).collect();
            self.carousel(ui, "locals", card, ids.len(), |s, ui, r, i| {
                s.local_card(ui, r, ids[i], acts)
            });
        }
        if !self.lib_artists.is_empty() {
            if self.section_head(
                ui,
                t!("Takip ettiklerin", "Artists you follow"),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::Following));
            }
            let list: Vec<Entry> = self.lib_artists.clone();
            self.carousel(ui, "arts", vec2(150.0, 200.0), list.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &list[i], acts)
            });
        }

        self.section_head(ui, t!("Keşfet", "Browse"), None);
        ui.label(
            RichText::new(t!(
                "Bir türe tıkla, o türdeki parçaları arasın.",
                "Pick a genre to search for it."
            ))
            .size(13.0)
            .color(p.secondary),
        );
        ui.add_space(10.0);
        genre_tiles(ui, acts);
    }

    /// Giriş yapılmamış ve geçmiş yokken üstteki karşılama bandı
    fn home_hero(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
        let p = theme::p();
        widgets::dgradient(
            ui.painter(),
            r,
            theme::darken(p.accent, 0.55),
            Color32::from_rgb(40, 20, 60),
        );
        ui.painter().text(
            r.min + vec2(32.0, 40.0),
            Align2::LEFT_TOP,
            t!("Bas ve dinle.", "Press play."),
            theme::bold(34.0),
            Color32::WHITE,
        );
        ui.painter().text(
            r.min + vec2(32.0, 88.0),
            Align2::LEFT_TOP,
            t!(
                "Ara, bir SoundCloud bağlantısı yapıştır ya da hesabını bağla.",
                "Search, paste a SoundCloud link, or connect your account."
            ),
            theme::regular(15.0),
            Color32::from_gray(230),
        );
        let br = Rect::from_min_size(r.min + vec2(32.0, 140.0), vec2(150.0, 40.0));
        let b = ui
            .interact(br, ui.id().with("hero_login"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(
            br,
            3.0,
            if b.hovered() {
                Color32::from_gray(235)
            } else {
                Color32::WHITE
            },
        );
        ui.painter().text(
            br.center(),
            Align2::CENTER_CENTER,
            t!("Giriş yap", "Sign in"),
            theme::bold(14.0),
            Color32::from_gray(20),
        );
        if b.clicked() {
            acts.push(Act::Login);
        }
        ui.add_space(30.0);
    }
}

/// "Keşfet" tür kutucukları (satıra sığdığı kadar)
pub(super) fn genre_tiles(ui: &mut egui::Ui, acts: &mut Vec<Act>) {
    let w = ui.available_width();
    let gap = 14.0;
    let cols = ((w + gap) / (180.0 + gap)).floor().max(2.0) as usize;
    let tw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
    let rows = QUICK_TAGS.len().div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (86.0 + gap)), Sense::hover());
    for (i, tag) in QUICK_TAGS.iter().enumerate() {
        let (row, col) = (i / cols, i % cols);
        let r = Rect::from_min_size(
            area.min + vec2(col as f32 * (tw + gap), row as f32 * (86.0 + gap)),
            vec2(tw, 86.0),
        );
        let resp = ui
            .interact(r, ui.id().with(("genre_tile", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let seed = tag
            .bytes()
            .fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64));
        let base = widgets::placeholder(seed);
        widgets::dgradient(ui.painter(), r, theme::darken(base, 0.6), base);
        if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, Color32::from_white_alpha(18));
        }
        ui.painter().text(
            r.left_bottom() + vec2(14.0, -14.0),
            Align2::LEFT_BOTTOM,
            *tag,
            theme::bold(18.0),
            Color32::WHITE,
        );
        if resp.clicked() {
            acts.push(Act::Search((*tag).to_owned()));
        }
    }
}
