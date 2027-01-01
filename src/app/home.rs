//! Rust, app/home.rs, Ana Sayfa — soundcloud.com düzeni: solda ruh hali çipleri, hızlı seçimler ve raflar,
//! sağda beğeniler/takip/geçmiş sütunu. Hepsi hesapsız çalışır.

use super::pages::Act;
use super::quickadd::{drag_sense, DragSrc};
use super::widgets::{self, one_line};
use super::{App, LibTab, QUICK_TAGS};
use crate::icons::{self, Icon};
use crate::sc::{Entry, Track};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense};

pub(super) const CARD: f32 = 172.0;
pub(super) const SIDE_W: f32 = 300.0;
pub(super) const SIDE_GAP: f32 = 40.0;

impl App {
    pub(super) fn home(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let sa = self.page_scroll("home_scroll");
        let out = sa.show(ui, |ui| {
            ui.add_space(28.0);
            self.two_columns(ui, acts, |s, ui, acts| s.home_main(ui, acts));
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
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
        let card = vec2(CARD, CARD + 50.0);
        let all = t!("Tümünü gör", "View all");
        self.home_top(ui, acts);
        self.new_year_strip(ui);
        self.recap_banner(ui);
        if self.recap.ready.is_none() {
            self.whats_new_strip(ui);
        }
        self.quick_picks(ui, acts);
        self.explore_row(ui);
        if self.settings.keep_places && !self.places.is_empty() {
            self.section_head(ui, t!("Kaldığın yerden", "Pick up where you left off"), None);
            let list: Vec<Track> = self.places.iter().take(20).map(|p| p.track.clone()).collect();
            self.carousel(ui, "places", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }

        if !self.home_related.is_empty() {
            self.section_head(ui, t!("Sana göre", "Made for you"), None);
            let list = self.home_related.clone();
            self.carousel(ui, "rel", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }
        if !self.locals.is_empty() {
            if self.section_head(ui, t!("Listelerin", "Your playlists"), Some(all)) {
                acts.push(Act::Lib(LibTab::Local));
            }
            let ids: Vec<u64> = self.locals.iter().map(|l| l.id).collect();
            self.carousel(ui, "locals", card, ids.len(), |s, ui, r, i| {
                s.local_card(ui, r, ids[i], acts)
            });
        }
        if !self.follow_news.is_empty() {
            if self.section_head(
                ui,
                t!("Takip ettiklerinden yeni", "New from artists you follow"),
                Some(all),
            ) {
                acts.push(Act::Feed);
            }
            let list: Vec<Track> = self.follow_news.iter().take(20).cloned().collect();
            self.carousel(ui, "news", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }
        let likes = self.likes_head(20);
        if !likes.is_empty() {
            if self.section_head(ui, t!("Beğenilerin", "Your likes"), Some(all)) {
                acts.push(Act::Lib(LibTab::Likes));
            }
            self.carousel(ui, "likes", card, likes.len(), |s, ui, r, i| {
                s.track_card(ui, r, &likes, i, acts)
            });
        }
        if !self.lib_playlists.is_empty() {
            if self.section_head(
                ui,
                t!("SoundCloud playlist'lerin", "Your SoundCloud playlists"),
                Some(all),
            ) {
                acts.push(Act::Lib(LibTab::Playlists));
            }
            let list: Vec<Entry> = self.lib_playlists.clone();
            self.carousel(ui, "pls", card, list.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &list[i], acts)
            });
        }
        // SoundCloud'un hazırladığı raflar (hesap gerekmez)
        let shelves = self.discover.clone();
        for (k, sh) in shelves.iter().enumerate() {
            self.section_head(ui, &sh.title, None);
            self.carousel(ui, &format!("disc{k}"), card, sh.entries.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &sh.entries[i], acts)
            });
        }
        if !self.lib_artists.is_empty() {
            if self.section_head(
                ui,
                t!(
                    "SoundCloud'da takip ettiklerin",
                    "Artists you follow on SoundCloud"
                ),
                Some(all),
            ) {
                acts.push(Act::Lib(LibTab::Following));
            }
            let list: Vec<Entry> = self.lib_artists.clone();
            self.carousel(ui, "arts", vec2(150.0, 200.0), list.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &list[i], acts)
            });
        }

        self.section_head(ui, t!("Türler", "Genres"), None);
        genre_tiles(ui, acts);
    }

    /// Selam, yenile düğmesi ve ruh hali çipleri
    fn home_top(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let hour = (super::pages::now_unix() + crate::stats::local_offset()).rem_euclid(86_400) / 3600;
        let hello = match hour {
            5..=11 => t!("Günaydın", "Good morning"),
            12..=17 => t!("İyi günler", "Good afternoon"),
            18..=22 => t!("İyi akşamlar", "Good evening"),
            _ => t!("İyi geceler", "Up late?"),
        };
        widgets::hrow(ui, 38.0, |ui| {
            ui.label(RichText::new(hello).font(theme::bold(28.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.home_busy > 0 {
                    ui.spinner();
                } else if icons::button(ui, Icon::Refresh, 32.0, false)
                    .on_hover_text(t!("Önerileri yenile (F5)", "Refresh suggestions (F5)"))
                    .clicked()
                {
                    acts.push(Act::RefreshHome);
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (tr, en, q) in MOODS {
                let name = if crate::i18n::en() { en } else { tr };
                if widgets::chip(ui, name, false).clicked() {
                    acts.push(Act::Search((*q).to_owned()));
                }
            }
        });
        ui.add_space(24.0);
    }

    /// Hızlı seçimler: üç satırlık sıkışık ızgara; tıklayınca hepsi sıraya girer
    fn quick_picks(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let list = self.quick_pick_list();
        if list.len() < 3 {
            return;
        }
        let head = t!("Hızlı seçimler", "Quick picks");
        if self.section_head(ui, head, Some(t!("Hepsini çal", "Play all"))) {
            acts.push(Act::PlayList(list.clone(), 0));
        }
        let w = ui.available_width();
        let cols = ((w / 270.0).floor() as usize).clamp(1, 4);
        let n = list.len().min(cols * 3);
        let (gap, row) = (10.0, 58.0);
        let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let rows = n.div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (row + gap)), Sense::hover());
        for i in 0..n {
            let t = &list[i];
            let r = Rect::from_min_size(
                area.min + vec2((i % cols) as f32 * (cw + gap), (i / cols) as f32 * (row + gap)),
                vec2(cw, row),
            );
            let resp = ui.interact(r, ui.id().with(("qp", t.id, i)), drag_sense(ui));
            self.drag_source(&resp, t, DragSrc::Other);
            let hov = ui.rect_contains_pointer(r) && self.drag.is_none();
            ui.painter()
                .rect_filled(r, theme::r(2.0, 10.0), if hov { p.surface_hi } else { p.card });
            let art = Rect::from_min_size(r.min, vec2(row, row));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, art.shrink(theme::r(0.0, 6.0)), tex, t.id, 0.0, false);
            let is_cur = self.is_current(t);
            if hov {
                ui.painter().circle_filled(art.center(), 15.0, p.accent);
                icons::paint(
                    ui.painter(),
                    if is_cur && self.is_playing() {
                        Icon::Pause
                    } else {
                        Icon::Play
                    },
                    Rect::from_center_size(art.center() + vec2(1.0, 0.0), vec2(10.0, 12.0)),
                    p.on_accent,
                );
            }
            let has = self.in_lists.contains(&t.id);
            let tw = r.right() - art.right() - 12.0 - if hov || has { 34.0 } else { 0.0 };
            let c = if is_cur { p.accent } else { p.text };
            ui.painter().galley(
                pos2(art.right() + 6.0, r.center().y - 17.0),
                one_line(ui, t.title(), theme::bold(13.0), c, tw),
                c,
            );
            ui.painter().galley(
                pos2(art.right() + 6.0, r.center().y + 2.0),
                one_line(ui, t.artist(), theme::regular(12.0), p.secondary, tw),
                p.secondary,
            );
            resp.context_menu(|ui| self.track_menu(ui, t, None, acts));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::PlayList(list.clone(), i));
            }
            if hov || has {
                let br = Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), vec2(28.0, 28.0));
                let id = ui.id().with(("qp_add", t.id, i));
                self.add_button(ui, br, t, id, false);
            }
        }
        ui.add_space(22.0);
    }

    /// Geçmiş, beğeniler ve önerilerden dönüşümlü seçki (tekrarsız)
    fn quick_pick_list(&self) -> Vec<Track> {
        let (h, l, r) = (&self.history, &self.likes, &self.home_related);
        let mut out: Vec<Track> = Vec::new();
        for i in 0..12 {
            for t in [h.get(i), l.get(i), r.get(i)].into_iter().flatten() {
                if out.iter().all(|x| x.id != t.id) && t.is_playable() {
                    out.push(t.clone());
                }
            }
        }
        out.truncate(12);
        out
    }
}

/// (Türkçe ad, İngilizce ad, arama)
const MOODS: &[(&str, &str, &str)] = &[
    ("Odaklan", "Focus", "focus ambient"),
    ("Rahatla", "Relax", "chill lofi"),
    ("Enerji", "Energy", "workout phonk"),
    ("Parti", "Party", "party house mix"),
    ("Uyku", "Sleep", "sleep piano"),
    ("Yolculuk", "Road trip", "night drive synthwave"),
    ("Hüzün", "Sad", "sad slowed"),
    ("Aşk", "Romance", "r&b love"),
    ("Oyun", "Gaming", "gaming drum and bass"),
];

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
            ui.painter()
                .rect_filled(r, theme::r(0.0, 14.0), theme::film(Color32::WHITE, 18));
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
