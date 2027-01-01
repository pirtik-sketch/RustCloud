//! Rust, app/library.rs, Kitaplık — büyük sekmeler (Genel Bakış, Beğeniler, Listelerim, Takip edilenler, Dosyalarım,
//! Çevrimdışı, Geçmiş; SoundCloud hesabı bağlıysa Playlist'ler ve Takipçiler de), kart ızgaraları

use super::home::CARD;
use super::pages::Act;
use super::{App, LibTab};
use crate::sc::{Entry, EntryKind, Track};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Rect, RichText, Sense};

const TABS: [LibTab; 9] = [
    LibTab::Overview,
    LibTab::Likes,
    LibTab::Local,
    LibTab::Playlists,
    LibTab::Following,
    LibTab::Followers,
    LibTab::Files,
    LibTab::Offline,
    LibTab::History,
];

/// Yalnızca SoundCloud hesabıyla anlamlı sekmeler; hesapsızken gösterilmez
pub(super) fn needs_account(t: LibTab) -> bool {
    matches!(t, LibTab::Playlists | LibTab::Followers)
}

pub(super) fn tab_name(t: LibTab) -> &'static str {
    match t {
        LibTab::Overview => t!("Genel Bakış", "Overview"),
        LibTab::Likes => t!("Beğeniler", "Likes"),
        LibTab::Playlists => t!("Playlist'ler", "Playlists"),
        LibTab::Following => t!("Takip edilenler", "Following"),
        LibTab::Followers => t!("Takipçiler", "Followers"),
        LibTab::History => t!("Geçmiş", "History"),
        LibTab::Local => t!("Listelerim", "My playlists"),
        LibTab::Offline => t!("Çevrimdışı", "Offline"),
        LibTab::Files => t!("Dosyalarım", "My files"),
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
                if self.me.is_none() && needs_account(tab) {
                    continue;
                }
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
                ui.painter().galley_with_override_text_color(r.min, g, c);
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

        let sa = self.page_scroll(("lib_scroll", self.page.lib_tab as u8));
        let mut near_end = false;
        let out = sa.show(ui, |ui| {
            match self.page.lib_tab {
                LibTab::Overview => self.lib_overview(ui, acts),
                LibTab::Local => self.lib_local(ui, acts),
                LibTab::Files => self.files_tab(ui, acts),
                LibTab::Likes | LibTab::History | LibTab::Offline => near_end = self.lib_tracks(ui, acts),
                LibTab::Playlists | LibTab::Following | LibTab::Followers => {
                    near_end = self.lib_entries(ui, acts)
                }
            }
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
        if near_end {
            self.load_more();
        }
    }

    fn lib_overview(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let card = vec2(CARD, CARD + 50.0);
        let all = Some(t!("Tümünü gör", "View all"));
        if self.section_head(ui, t!("Listelerim", "My playlists"), all) {
            acts.push(Act::Lib(LibTab::Local));
        }
        let ids: Vec<u64> = self.locals.iter().map(|l| l.id).collect();
        self.carousel(ui, "ov_local", card, ids.len() + 1, |s, ui, r, i| {
            if i == 0 {
                new_card(ui, r, false, acts);
            } else {
                s.local_card(ui, r, ids[i - 1], acts);
            }
        });
        if self.section_head(ui, t!("Beğeniler", "Likes"), all) {
            acts.push(Act::Lib(LibTab::Likes));
        }
        let likes = self.likes_head(20);
        if likes.is_empty() {
            empty_line(
                ui,
                t!(
                    "Henüz beğeni yok. Bir parçanın kalbine bas; hesap gerekmez.",
                    "No likes yet. Tap a track's heart; no account needed."
                ),
            );
        } else {
            self.carousel(ui, "ov_likes", card, likes.len(), |s, ui, r, i| {
                s.track_card(ui, r, &likes, i, acts)
            });
        }
        if !self.history.is_empty() {
            if self.section_head(ui, t!("Son çalınanlar", "Recently played"), all) {
                acts.push(Act::Lib(LibTab::History));
            }
            let list: Vec<Track> = self.history.iter().take(20).cloned().collect();
            self.carousel(ui, "ov_hist", card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, &list, i, acts)
            });
        }
        if self.me.is_some() {
            if self.section_head(ui, t!("SoundCloud playlist'leri", "SoundCloud playlists"), all) {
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
        }
        if self.section_head(ui, t!("Takip edilenler", "Following"), all) {
            acts.push(Act::Lib(LibTab::Following));
        }
        let arts = self.followed_entries();
        if arts.is_empty() {
            empty_line(
                ui,
                t!(
                    "Henüz kimseyi takip etmiyorsun. Bir sanatçının sayfasında “Takip et”e bas.",
                    "You're not following anyone yet. Press “Follow” on an artist's page."
                ),
            );
        } else {
            self.carousel(ui, "ov_arts", vec2(150.0, 200.0), arts.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &arts[i], acts)
            });
        }
    }

    /// Uygulamada ve (varsa) hesapta takip edilenler, tekrarsız
    pub(super) fn followed_entries(&self) -> Vec<Entry> {
        self.follows
            .iter()
            .map(super::personal::artist_entry)
            .chain(
                self.lib_artists
                    .iter()
                    .filter(|e| !self.follow_ids.contains(&super::entry_id(e)))
                    .cloned(),
            )
            .collect()
    }

    /// Beğeniler / Geçmiş: süzgeç + parça kartı ızgarası. Sona yaklaşıldıysa true.
    fn lib_tracks(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) -> bool {
        let p = theme::p();
        let tab = self.page.lib_tab;
        let hist = tab == LibTab::History;
        super::widgets::hrow(ui, 34.0, |ui| {
            let title = match tab {
                LibTab::History => t!("Son dinlediklerin", "Hear the tracks you've played:").to_owned(),
                LibTab::Offline => {
                    let mb = *self
                        .offline_mb
                        .get_or_insert_with(|| crate::cache::offline_bytes() / (1024 * 1024));
                    tf!(
                        "İnternetsiz çalınabilen {} parça · {} MB",
                        "{} tracks playable without internet · {} MB",
                        self.offline_ids.len(),
                        mb
                    )
                }
                _ => t!("Beğendiğin parçalar", "Hear the tracks you've liked:").to_owned(),
            };
            ui.label(RichText::new(title).size(15.0).color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.page.tracks.is_empty()
                    && super::widgets::accent_button(ui, t!("Hepsini çal", "Play all")).clicked()
                {
                    acts.push(Act::PlayList(self.page.tracks.clone(), 0));
                }
                if tab == LibTab::Likes
                    && self.page.tracks.len() >= 4
                    && super::widgets::pill(ui, t!("Şarkı bilmece", "Name that song"), false).clicked()
                {
                    self.open_quiz();
                }
                if tab == LibTab::Offline {
                    if let Some((left, f)) = self.pin_status() {
                        ui.label(
                            RichText::new(tf!(
                                "{} parça iniyor · %{}",
                                "Saving {} · {}%",
                                left,
                                (f * 100.0) as u32
                            ))
                            .size(13.0)
                            .color(p.accent),
                        );
                    }
                }
                if hist
                    && !self.history.is_empty()
                    && super::widgets::pill(ui, t!("Geçmişi temizle", "Clear history"), false).clicked()
                {
                    self.clear_history();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.page.filter)
                        .margin(vec2(10.0, 7.0))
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
                match tab {
                    _ if !f.is_empty() => t!("Eşleşen parça yok.", "No matching tracks."),
                    LibTab::Offline => t!(
                        "Bir parçaya sağ tıkla → “Çevrimdışı sakla”. Listelerin için de aynı düğme var.",
                        "Right-click a track → “Save for offline”. Playlists have the same button."
                    ),
                    LibTab::Likes => t!(
                        "Henüz beğeni yok. Bir parçanın kalbine bas; hesap gerekmez.",
                        "No likes yet. Tap a track's heart; no account needed."
                    ),
                    _ => t!("Burada henüz bir şey yok.", "Nothing here yet."),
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
        super::widgets::hrow(ui, 34.0, |ui| {
            ui.label(RichText::new(title).size(15.0).color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.page.filter)
                        .margin(vec2(10.0, 7.0))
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
                let label_w = if s.is_following(uid) { 86.0 } else { 74.0 };
                let a = super::pages::artist_of(e, uid);
                s.follow_button(ui, pos2(mid.x + label_w / 2.0, mid.y), a, acts);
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

    /// Listelerim: "+ Yeni liste" kartı ve liste kartları
    fn lib_local(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        super::widgets::hrow(ui, 34.0, |ui| {
            ui.label(
                RichText::new(t!(
                    "Parçaların üstündeki “+” tek tıkla ekler; sürükleyip de bırakabilirsin.",
                    "The “+” on any track adds it in one click; you can also drag tracks here."
                ))
                .size(15.0)
                .color(p.secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if super::widgets::pill(
                    ui,
                    t!("Spotify / YouTube'dan aktar", "Import from Spotify / YouTube"),
                    false,
                )
                .clicked()
                {
                    acts.push(Act::Import);
                }
            });
        });
        ui.add_space(16.0);
        let ids: Vec<u64> = self.locals.iter().map(|l| l.id).collect();
        self.grid(
            ui,
            vec2(CARD, CARD + 50.0),
            ids.len() + 2,
            |s, ui, r, i| match i {
                0 => new_card(ui, r, false, acts),
                1 => new_card(ui, r, true, acts),
                i => s.local_card(ui, r, ids[i - 2], acts),
            },
        );
    }

    /// Yerel liste kartı: ilk parçanın kapağı, ad, parça sayısı
    pub(super) fn local_card(&mut self, ui: &mut egui::Ui, r: Rect, id: u64, acts: &mut Vec<Act>) {
        let p = theme::p();
        let Some(l) = self.locals.iter().find(|l| l.id == id) else {
            return;
        };
        let (name, n, offline) = (l.name.clone(), l.tracks.len(), l.offline);
        let ruled = l.rule.is_some();
        let (covers, own_cover) = (l.covers(), l.cover.is_some());
        let target = self.quick_target() == Some(id);
        let art = Rect::from_min_size(r.min, vec2(r.width(), r.width()));
        let resp = ui.interact(r, ui.id().with(("local_card", id)), Sense::click());
        // `resp.hovered()` oynat düğmesinin üstünde false olur: düğme kaybolur, kart yine görünür, düğme döner…
        let hov = ui.rect_contains_pointer(r) && self.drag.is_none();
        let rad = super::widgets::art_radius(art, 2.0);
        if hov && !p.classic {
            super::widgets::shadow(ui.painter(), art, rad, 22.0, 110);
        }
        self.list_cover(ui, art, id, &covers);
        // "+" bu listeye ekliyorsa ya da liste çevrimdışıysa köşede rozet
        let mut bx = art.left() + 8.0;
        for (show, icon) in [
            (target, crate::icons::Icon::Bolt),
            (ruled, crate::icons::Icon::Refresh),
            (offline, crate::icons::Icon::Download),
        ] {
            if !show {
                continue;
            }
            let badge = Rect::from_min_size(pos2(bx, art.top() + 8.0), vec2(22.0, 22.0));
            ui.painter()
                .rect_filled(badge, 11.0, egui::Color32::from_black_alpha(190));
            crate::icons::paint(ui.painter(), icon, badge.shrink(5.5), p.accent);
            bx += 26.0;
        }
        if hov {
            ui.painter()
                .rect_filled(art, rad, egui::Color32::from_black_alpha(70));
            let c = pos2(art.right() - 26.0, art.bottom() - 26.0);
            let pr = Rect::from_center_size(c, vec2(38.0, 38.0));
            ui.painter().circle_filled(c, 19.0, p.accent);
            crate::icons::paint(
                ui.painter(),
                crate::icons::Icon::Play,
                Rect::from_center_size(c + vec2(1.5, 0.0), vec2(13.0, 15.0)),
                p.on_accent,
            );
            let play = ui
                .interact(pr, ui.id().with(("local_play", id)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if play.clicked() {
                acts.push(Act::PlayList(self.list_tracks(id), 0));
                return;
            }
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
            ui.set_min_width(220.0);
            let mut item = |ui: &mut egui::Ui, text: &str, a: Act| {
                if ui.button(text).clicked() {
                    acts.push(a);
                    ui.close_menu();
                }
            };
            item(ui, t!("Yeniden adlandır", "Rename"), Act::RenameLocal(id));
            if ruled {
                item(
                    ui,
                    t!("Kuralı düzenle…", "Edit the rule…"),
                    Act::EditRule(Some(id)),
                );
            } else if !target {
                item(
                    ui,
                    t!("“+” bu listeye eklesin", "Make “+” add to this list"),
                    Act::QuickTarget(id),
                );
            }
            item(
                ui,
                if offline {
                    t!("Çevrimdışı tutmayı bırak", "Stop keeping offline")
                } else {
                    t!("Hep çevrimdışı tut", "Keep offline")
                },
                Act::ListOffline(id),
            );
            item(
                ui,
                t!("Kapak resmi seç…", "Choose a cover picture…"),
                Act::PickCover(id),
            );
            if own_cover {
                item(
                    ui,
                    t!("Kapak resmini kaldır", "Remove the cover picture"),
                    Act::DropCover(id),
                );
            }
            item(
                ui,
                t!("Dosyaya aktar (CSV)", "Export to a file (CSV)"),
                Act::ExportLocal(id),
            );
            item(ui, t!("Sil", "Delete"), Act::DeleteLocal(id));
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::OpenLocal(id));
        }
    }

    /// Liste kapağı: dört parça varsa 2×2 mozaik, yoksa ilk kapak
    pub(super) fn list_cover(&mut self, ui: &egui::Ui, art: Rect, id: u64, covers: &[String]) {
        let seed = id.wrapping_mul(7919);
        if covers.len() < 4 || theme::p().classic {
            let tex = covers.first().and_then(|u| self.art_tex(u));
            super::widgets::art(ui, art, tex, seed, 2.0, false);
            return;
        }
        let rad = super::widgets::art_radius(art, 2.0);
        let h = art.size() / 2.0;
        for (k, u) in covers.iter().take(4).enumerate() {
            let q = Rect::from_min_size(art.min + vec2((k % 2) as f32 * h.x, (k / 2) as f32 * h.y), h);
            let round = |on: bool| if on { rad } else { 0.0 };
            let corners = egui::Rounding {
                nw: round(k == 0),
                ne: round(k == 1),
                sw: round(k == 2),
                se: round(k == 3),
            };
            match self.art_tex(u) {
                Some(t) => {
                    egui::Image::new((t, q.size())).rounding(corners).paint_at(ui, q);
                }
                None => {
                    let c = theme::darken(super::widgets::placeholder(seed + k as u64 * 977), 0.6);
                    ui.painter().rect_filled(q, corners, c);
                }
            }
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

/// "Yeni liste" ve "Kendini yenileyen liste" kartları
fn new_card(ui: &mut egui::Ui, r: Rect, ruled: bool, acts: &mut Vec<Act>) {
    let p = theme::p();
    let art = Rect::from_min_size(r.min, vec2(r.width(), r.width()));
    let resp = ui
        .interact(r, ui.id().with(("new_local", ruled)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let rad = super::widgets::art_radius(art, 2.0);
    ui.painter()
        .rect_filled(art, rad, if resp.hovered() { p.surface_hi } else { p.surface });
    ui.painter()
        .rect_stroke(art, rad, egui::Stroke::new(1.0_f32, p.outline));
    crate::icons::paint(
        ui.painter(),
        if ruled {
            crate::icons::Icon::Refresh
        } else {
            crate::icons::Icon::Plus
        },
        Rect::from_center_size(art.center(), vec2(36.0, 36.0)),
        if resp.hovered() { p.accent } else { p.secondary },
    );
    ui.painter().text(
        pos2(r.left(), art.bottom() + 8.0),
        egui::Align2::LEFT_TOP,
        if ruled {
            t!("Kendini yenileyen liste", "Self-refreshing playlist")
        } else {
            t!("Yeni liste", "New playlist")
        },
        theme::bold(14.0),
        p.text,
    );
    if ruled {
        let text = t!("En çok dinlediklerin gibi", "Like your most played");
        let g = super::widgets::one_line(ui, text, theme::regular(12.0), p.secondary, r.width());
        ui.painter()
            .galley(pos2(r.left(), art.bottom() + 28.0), g, p.secondary);
    }
    if resp.clicked() {
        acts.push(match ruled {
            true => Act::EditRule(None),
            false => Act::NewLocal(Vec::new()),
        });
    }
}
