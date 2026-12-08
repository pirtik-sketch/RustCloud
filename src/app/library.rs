//! Rust, app/library.rs, Kitaplık — büyük sekmeler (Genel Bakış, Beğeniler, Playlist'ler, Takip edilenler,
//! Takipçiler, Geçmiş), kart ızgaraları

use super::home::CARD;
use super::pages::Act;
use super::{App, LibTab};
use crate::sc::{Entry, EntryKind, Track};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Rect, RichText, Sense};

const TABS: [LibTab; 7] = [
    LibTab::Overview,
    LibTab::Likes,
    LibTab::Playlists,
    LibTab::Local,
    LibTab::Following,
    LibTab::Followers,
    LibTab::History,
];

fn tab_name(t: LibTab) -> &'static str {
    match t {
        LibTab::Overview => t!("Genel Bakış", "Overview"),
        LibTab::Likes => t!("Beğeniler", "Likes"),
        LibTab::Playlists => t!("Playlist'ler", "Playlists"),
        LibTab::Following => t!("Takip edilenler", "Following"),
        LibTab::Followers => t!("Takipçiler", "Followers"),
        LibTab::History => t!("Geçmiş", "History"),
        LibTab::Local => t!("Yerel listeler", "Local"),
    }
}

impl App {
    pub(super) fn library(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        ui.add_space(22.0);
        // sekmeler
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 26.0;
            for tab in TABS {
                let sel = self.page.lib_tab == tab;
                let g = ui
                    .painter()
                    .layout_no_wrap(tab_name(tab).to_owned(), theme::bold(20.0), p.text);
                let (r, resp) = ui.allocate_exact_size(g.size() + vec2(0.0, 14.0), Sense::click());
                let c = if sel || resp.hovered() {
                    p.text
                } else {
                    p.secondary
                };
                ui.painter().galley(r.min, g, c);
                if sel {
                    ui.painter().rect_filled(
                        Rect::from_min_max(pos2(r.left(), r.bottom() - 3.0), r.max),
                        0.0,
                        p.accent,
                    );
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !sel {
                    acts.push(Act::Lib(tab));
                }
            }
        });
        let y = ui.cursor().top();
        ui.painter().line_segment(
            [pos2(ui.max_rect().left(), y), pos2(ui.max_rect().right(), y)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
        ui.add_space(22.0);

        if self.me.is_none()
            && !matches!(
                self.page.lib_tab,
                LibTab::History | LibTab::Overview | LibTab::Local
            )
        {
            ui.label(
                RichText::new(t!("Bu bölüm için giriş yapmalısın.", "Sign in to see this."))
                    .color(p.secondary),
            );
            return;
        }
        let mut sa = egui::ScrollArea::vertical()
            .id_salt(("lib_scroll", self.page.lib_tab as u8))
            .auto_shrink(false);
        if std::mem::take(&mut self.scroll_reset) {
            sa = sa.vertical_scroll_offset(0.0);
        }
        let mut near_end = false;
        sa.show(ui, |ui| {
            match self.page.lib_tab {
                LibTab::Overview => self.lib_overview(ui, acts),
                LibTab::Local => self.lib_local(ui, acts),
                LibTab::Likes | LibTab::History => near_end = self.lib_tracks(ui, acts),
                LibTab::Playlists | LibTab::Following | LibTab::Followers => {
                    near_end = self.lib_entries(ui, acts)
                }
            }
            ui.add_space(40.0);
        });
        if near_end {
            self.load_more();
        }
    }

    fn lib_overview(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let card = vec2(CARD, CARD + 50.0);
        if !self.history.is_empty() {
            if self.section_head(
                ui,
                t!("Son çalınanlar", "Recently played"),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::History));
            }
            let list: Vec<Track> = self.history.iter().take(20).cloned().collect();
            self.carousel(ui, "ov_hist", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }
        if !self.locals.is_empty() {
            if self.section_head(
                ui,
                t!("Yerel listeler", "Local playlists"),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::Local));
            }
            let ids: Vec<u64> = self.locals.iter().map(|l| l.id).collect();
            self.carousel(
                ui,
                "ov_local",
                vec2(CARD, CARD + 50.0),
                ids.len(),
                |s, ui, r, i| s.local_card(ui, r, ids[i], acts),
            );
        }
        if self.me.is_none() {
            ui.label(
                RichText::new(t!(
                    "Beğenilerini, playlist'lerini ve takip ettiklerini görmek için giriş yap.",
                    "Sign in to see your likes, playlists and following."
                ))
                .color(p.secondary),
            );
            ui.add_space(10.0);
            if super::widgets::pill(ui, t!("Giriş yap", "Sign in"), true).clicked() {
                acts.push(Act::Login);
            }
            return;
        }
        if self.section_head(ui, t!("Beğeniler", "Likes"), Some(t!("Tümünü gör", "View all"))) {
            acts.push(Act::Lib(LibTab::Likes));
        }
        let list: Vec<Track> = self.likes_preview.iter().take(20).cloned().collect();
        if list.is_empty() {
            empty_line(ui, t!("Henüz beğeni yok.", "No likes yet."));
        } else {
            self.carousel(ui, "ov_likes", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }
        if self.section_head(
            ui,
            t!("Playlist'ler", "Playlists"),
            Some(t!("Tümünü gör", "View all")),
        ) {
            acts.push(Act::Lib(LibTab::Playlists));
        }
        let pls: Vec<Entry> = self.lib_playlists.clone();
        if pls.is_empty() {
            empty_line(ui, t!("Henüz playlist yok.", "No playlists yet."));
        } else {
            self.carousel(ui, "ov_pls", card, pls.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &pls[i], acts)
            });
        }
        if self.section_head(
            ui,
            t!("Takip edilenler", "Following"),
            Some(t!("Tümünü gör", "View all")),
        ) {
            acts.push(Act::Lib(LibTab::Following));
        }
        let arts: Vec<Entry> = self.lib_artists.clone();
        if arts.is_empty() {
            empty_line(
                ui,
                t!(
                    "Henüz kimseyi takip etmiyorsun.",
                    "You're not following anyone yet."
                ),
            );
        } else {
            self.carousel(ui, "ov_arts", vec2(150.0, 200.0), arts.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &arts[i], acts)
            });
        }
    }

    /// Beğeniler / Geçmiş: süzgeç + parça kartı ızgarası. Sona yaklaşıldıysa true.
    fn lib_tracks(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) -> bool {
        let p = theme::p();
        let hist = self.page.lib_tab == LibTab::History;
        ui.horizontal(|ui| {
            let title = if hist {
                t!("Son dinlediklerin", "Hear the tracks you've played:")
            } else {
                t!("Beğendiğin parçalar", "Hear the tracks you've liked:")
            };
            ui.label(RichText::new(title).size(15.0).color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if hist
                    && !self.history.is_empty()
                    && super::widgets::pill(ui, t!("Geçmişi temizle", "Clear history"), false).clicked()
                {
                    self.clear_history();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.page.filter)
                        .hint_text(t!("Süz", "Filter"))
                        .desired_width(200.0),
                );
            });
        });
        ui.add_space(16.0);
        let f = self.page.filter.to_lowercase();
        let list: Vec<Track> = self
            .page
            .tracks
            .iter()
            .filter(|t| {
                f.is_empty()
                    || t.title().to_lowercase().contains(&f)
                    || t.artist().to_lowercase().contains(&f)
            })
            .cloned()
            .collect();
        let near = self.grid(ui, vec2(CARD, CARD + 50.0), list.len(), |s, ui, r, i| {
            s.track_card(ui, r, &list, i, acts)
        });
        if self.searching {
            ui.add_space(10.0);
            ui.vertical_centered(|ui| ui.spinner());
        } else if list.is_empty() {
            empty_line(
                ui,
                if f.is_empty() {
                    t!("Burada henüz bir şey yok.", "Nothing here yet.")
                } else {
                    t!("Eşleşen parça yok.", "No matching tracks.")
                },
            );
        }
        near && f.is_empty() && !hist
    }

    /// Playlist'ler / Takip edilenler / Takipçiler ızgarası
    fn lib_entries(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) -> bool {
        let p = theme::p();
        let tab = self.page.lib_tab;
        let title = match tab {
            LibTab::Playlists => t!(
                "Playlist'lerin ve beğendiğin playlist'ler:",
                "Hear your own playlists and the playlists you've liked:"
            ),
            LibTab::Following => t!(
                "Takip ettiğin kişiler:",
                "Hear what the people you follow have posted:"
            ),
            _ => t!("Seni takip edenler:", "People who follow you:"),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(15.0).color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.page.filter)
                        .hint_text(t!("Süz", "Filter"))
                        .desired_width(200.0),
                );
            });
        });
        ui.add_space(16.0);
        let f = self.page.filter.to_lowercase();
        let list: Vec<Entry> = self
            .page
            .entries
            .iter()
            .filter(|e| f.is_empty() || e.title.to_lowercase().contains(&f))
            .cloned()
            .collect();
        let users = tab != LibTab::Playlists;
        let card = if users {
            vec2(160.0, 250.0)
        } else {
            vec2(CARD, CARD + 50.0)
        };
        let near = self.grid(ui, card, list.len(), |s, ui, r, i| {
            let e = &list[i];
            s.entry_card(ui, r, e, acts);
            if let EntryKind::User(uid) = e.kind {
                let mid = pos2(r.center().x, r.top() + r.width() + 70.0);
                let label_w = if s.following.contains(&uid) { 86.0 } else { 74.0 };
                s.follow_button(ui, pos2(mid.x + label_w / 2.0, mid.y), uid, e.url.clone(), acts);
            }
        });
        if self.searching {
            ui.add_space(10.0);
            ui.vertical_centered(|ui| ui.spinner());
        } else if list.is_empty() {
            empty_line(ui, t!("Burada henüz bir şey yok.", "Nothing here yet."));
        }
        near && f.is_empty()
    }

    /// Yerel listeler: "+ Yeni liste" kartı ve liste kartları
    fn lib_local(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        ui.label(
            RichText::new(t!(
                "Bu bilgisayarda tutulan listelerin. Parçalara sağ tıkla → “Yerel listeye ekle”.",
                "Playlists kept on this computer. Right-click a track → “Add to local playlist”."
            ))
            .size(15.0)
            .color(p.secondary),
        );
        ui.add_space(16.0);
        let ids: Vec<u64> = self.locals.iter().map(|l| l.id).collect();
        self.grid(ui, vec2(CARD, CARD + 50.0), ids.len() + 1, |s, ui, r, i| {
            if i == 0 {
                new_local_card(ui, r, acts);
            } else {
                s.local_card(ui, r, ids[i - 1], acts);
            }
        });
    }

    /// Yerel liste kartı: ilk parçanın kapağı, ad, parça sayısı
    pub(super) fn local_card(&mut self, ui: &mut egui::Ui, r: Rect, id: u64, acts: &mut Vec<Act>) {
        let p = theme::p();
        let Some(l) = self.locals.iter().find(|l| l.id == id) else {
            return;
        };
        let (name, n, url) = (l.name.clone(), l.tracks.len(), l.art_url());
        let art = Rect::from_min_size(r.min, vec2(r.width(), r.width()));
        let resp = ui.interact(r, ui.id().with(("local_card", id)), Sense::click());
        let tex = url.as_deref().and_then(|u| self.art_tex(u));
        super::widgets::art(ui, art, tex, id.wrapping_mul(7919), 2.0, false);
        // köşede "yerel" rozeti
        let badge = Rect::from_min_size(art.min + vec2(8.0, 8.0), vec2(22.0, 22.0));
        ui.painter()
            .rect_filled(badge, 3.0, egui::Color32::from_black_alpha(170));
        crate::icons::paint(
            ui.painter(),
            crate::icons::Icon::Library,
            badge.shrink(5.0),
            egui::Color32::WHITE,
        );
        if resp.hovered() {
            ui.painter()
                .rect_filled(art, 2.0, egui::Color32::from_black_alpha(70));
        }
        ui.painter().galley(
            pos2(r.left(), art.bottom() + 8.0),
            super::widgets::one_line(ui, &name, theme::bold(14.0), p.text, r.width()),
            p.text,
        );
        let sub = tf!("{} parça", "{} tracks", n);
        ui.painter().galley(
            pos2(r.left(), art.bottom() + 28.0),
            super::widgets::one_line(ui, &sub, theme::regular(12.0), p.secondary, r.width()),
            p.secondary,
        );
        resp.context_menu(|ui| {
            if ui.button(t!("Yeniden adlandır", "Rename")).clicked() {
                acts.push(Act::RenameLocal(id));
                ui.close_menu();
            }
            if ui.button(t!("Sil", "Delete")).clicked() {
                acts.push(Act::DeleteLocal(id));
                ui.close_menu();
            }
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::OpenLocal(id));
        }
    }

    /// Satır satır kart ızgarası; yalnızca görünen kartları çizer. Son satır görünürse true.
    pub(super) fn grid(
        &mut self,
        ui: &mut egui::Ui,
        card: egui::Vec2,
        n: usize,
        mut draw: impl FnMut(&mut Self, &mut egui::Ui, Rect, usize),
    ) -> bool {
        if n == 0 {
            return false;
        }
        let gap = 22.0;
        let w = ui.available_width();
        let cols = ((w + gap) / (card.x + gap)).floor().max(1.0) as usize;
        let rows = n.div_ceil(cols);
        let row_h = card.y + 24.0;
        let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * row_h), Sense::hover());
        let mut last_visible = false;
        for i in 0..n {
            let (row, col) = (i / cols, i % cols);
            let r = Rect::from_min_size(
                area.min + vec2(col as f32 * (card.x + gap), row as f32 * row_h),
                card,
            );
            if ui.is_rect_visible(r) {
                draw(self, ui, r, i);
                if row + 1 == rows {
                    last_visible = true;
                }
            }
        }
        last_visible
    }
}

fn empty_line(ui: &mut egui::Ui, text: &str) {
    let p = theme::p();
    ui.label(RichText::new(text).size(14.0).color(p.secondary));
    ui.add_space(26.0);
}

fn new_local_card(ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Act>) {
    let p = theme::p();
    let art = Rect::from_min_size(r.min, vec2(r.width(), r.width()));
    let resp = ui
        .interact(r, ui.id().with("new_local"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter()
        .rect_filled(art, 2.0, if resp.hovered() { p.surface_hi } else { p.surface });
    ui.painter()
        .rect_stroke(art, 2.0, egui::Stroke::new(1.0_f32, p.outline));
    crate::icons::paint(
        ui.painter(),
        crate::icons::Icon::Plus,
        Rect::from_center_size(art.center(), vec2(36.0, 36.0)),
        if resp.hovered() { p.accent } else { p.secondary },
    );
    ui.painter().text(
        pos2(r.left(), art.bottom() + 8.0),
        egui::Align2::LEFT_TOP,
        t!("Yeni liste", "New playlist"),
        theme::bold(14.0),
        p.text,
    );
    if resp.clicked() {
        acts.push(Act::NewLocal(Vec::new()));
    }
}
