//! Rust, app/profile.rs, sanatçı profili — soundcloud.com düzeni: afiş + yuvarlak avatar + siyah kutulu ad,
//! sekmeler (Hepsi, Popüler parçalar, Parçalar, Albümler, Playlist'ler, Repostlar), sağda sayılar/açıklama/bağlantılar

use super::home::CARD;
use super::pages::{black_box, small_btn, Act};
use super::widgets::{self, one_line};
use super::App;
use crate::icons::{self, Icon};
use crate::local::Artist;
use crate::sc::{Entry, ProfileTab, Track};
use crate::theme;
use crate::util::fmt_count;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense};

const BANNER_H: f32 = 260.0;

const TABS: [ProfileTab; 7] = [
    ProfileTab::All,
    ProfileTab::Popular,
    ProfileTab::Tracks,
    ProfileTab::Albums,
    ProfileTab::Playlists,
    ProfileTab::Likes,
    ProfileTab::Reposts,
];

fn tab_name(t: ProfileTab) -> &'static str {
    match t {
        ProfileTab::All => t!("Hepsi", "All"),
        ProfileTab::Popular => t!("Popüler parçalar", "Popular tracks"),
        ProfileTab::Tracks => t!("Parçalar", "Tracks"),
        ProfileTab::Albums => t!("Albümler", "Albums"),
        ProfileTab::Playlists => t!("Playlist'ler", "Playlists"),
        ProfileTab::Likes => t!("Beğeniler", "Likes"),
        ProfileTab::Reposts => t!("Repostlar", "Reposts"),
    }
}

impl App {
    pub(super) fn profile_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let sa = self.page_scroll(("profile", self.page.user));
        let mut near_end = false;
        let out = sa.show(ui, |ui| {
            ui.add_space(16.0);
            let (banner, _) = ui.allocate_exact_size(vec2(ui.available_width(), BANNER_H), Sense::hover());
            self.profile_banner(ui, banner);
            ui.add_space(14.0);
            self.profile_tabs(ui, acts);
            ui.add_space(26.0);
            self.columns(
                ui,
                acts,
                |s, ui, acts| near_end = s.profile_main(ui, acts),
                |s, ui, acts| s.profile_side(ui, acts),
            );
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
        if near_end {
            self.load_more();
        }
    }

    /// Afiş görseli (yoksa avatar renginden geçiş), yuvarlak avatar, siyah kutulu ad
    fn profile_banner(&mut self, ui: &mut egui::Ui, r: Rect) {
        let prof = self.page.profile.clone();
        let avatar_url = self.page.art.clone();
        let seed = self.page.user.unwrap_or(1);
        let banner = prof.as_ref().and_then(|p| p.banner_url.clone());
        match banner.as_deref().and_then(|u| self.art_tex_sized(u)) {
            Some((tex, size)) => {
                // kaplayacak şekilde ortadan kırp
                let (ta, ra) = (size.x / size.y.max(1.0), r.width() / r.height());
                let uv = if ta > ra {
                    let w = ra / ta;
                    Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
                } else {
                    let h = ta / ra;
                    Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
                };
                egui::Image::new((tex, r.size()))
                    .uv(uv)
                    .rounding(theme::r(0.0, 14.0))
                    .paint_at(ui, r);
            }
            None => {
                let tint = avatar_url
                    .as_deref()
                    .and_then(|u| self.art_tint(u))
                    .unwrap_or_else(|| widgets::placeholder(seed));
                widgets::dgradient(
                    ui.painter(),
                    r,
                    theme::darken(tint, 0.9),
                    theme::darken(tint, 0.3),
                );
            }
        }
        let av_s = (r.height() - 50.0).min(200.0);
        let av = Rect::from_min_size(pos2(r.left() + 30.0, r.center().y - av_s / 2.0), vec2(av_s, av_s));
        let tex = avatar_url.as_deref().and_then(|u| self.art_tex(u));
        ui.painter()
            .circle_filled(av.center(), av_s / 2.0 + 2.0, Color32::from_black_alpha(90));
        widgets::art(ui, av, tex, seed, 0.0, true);

        let tx = av.right() + 30.0;
        let max_w = (r.right() - tx - 30.0).max(120.0);
        let name = self.page.title.clone();
        let g = one_line(ui, &name, theme::bold(28.0), Color32::WHITE, max_w - 50.0);
        let verified = prof.as_ref().is_some_and(|p| p.verified);
        let extra = if verified { 32.0 } else { 0.0 };
        let nr = Rect::from_min_size(pos2(tx, r.top() + 50.0), g.size() + vec2(16.0 + extra, 12.0));
        ui.painter()
            .rect_filled(nr, theme::r(0.0, 6.0), Color32::from_black_alpha(230));
        ui.painter().galley(nr.min + vec2(8.0, 6.0), g, Color32::WHITE);
        if verified {
            let c = pos2(nr.right() - 20.0, nr.center().y);
            ui.painter()
                .circle_filled(c, 9.0, Color32::from_rgb(56, 132, 255));
            ui.painter().line_segment(
                [c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.5)],
                egui::Stroke::new(2.0_f32, Color32::WHITE),
            );
            ui.painter().line_segment(
                [c + vec2(-1.0, 3.5), c + vec2(4.5, -3.5)],
                egui::Stroke::new(2.0_f32, Color32::WHITE),
            );
        }
        let mut y = nr.bottom() + 8.0;
        if let Some(p) = &prof {
            if !p.full_name.is_empty() && p.full_name != p.username {
                let b = black_box(
                    ui,
                    pos2(tx, y),
                    p.full_name.clone(),
                    theme::bold(17.0),
                    Color32::from_gray(225),
                );
                y = b.bottom() + 6.0;
            }
            if !p.city.is_empty() {
                black_box(
                    ui,
                    pos2(tx, y),
                    p.city.clone(),
                    theme::regular(13.0),
                    Color32::from_gray(200),
                );
            }
        }
    }

    /// Sekmeler solda, eylem düğmeleri sağda
    fn profile_tabs(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let cur = self.page.prof_tab;
        let mut x = row.left();
        for tab in TABS {
            let sel = cur == tab;
            let g = ui
                .painter()
                .layout_no_wrap(tab_name(tab).to_owned(), theme::bold(15.0), p.text);
            let tr = Rect::from_min_size(pos2(x, row.top()), vec2(g.size().x, row.height()));
            if tr.right() > row.right() - 380.0 && tab != TABS[0] {
                break; // dar pencere: sığmayan sekmeler gizlenir (yine de ...'dan ulaşılır)
            }
            let resp = ui
                .interact(tr, ui.id().with(("ptab", tab as u8)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let c = if sel || resp.hovered() {
                p.text
            } else {
                p.secondary
            };
            let at = pos2(x, tr.center().y - g.size().y / 2.0);
            ui.painter().galley_with_override_text_color(at, g, c);
            if sel {
                ui.painter().rect_filled(
                    Rect::from_min_max(pos2(tr.left(), tr.bottom() - 2.0), tr.max),
                    0.0,
                    p.text,
                );
            }
            if resp.clicked() && !sel {
                acts.push(Act::ProfTab(tab));
            }
            x = tr.right() + 22.0;
        }
        // sağdaki düğmeler: İstasyon, Takip et, Paylaş, …
        let follows = self.page.user.is_some_and(|u| self.is_following(u));
        let follow_label = if follows {
            t!("Takiptesin", "Following")
        } else {
            t!("Takip et", "Follow")
        };
        let labels = [t!("İstasyon", "Station"), follow_label, t!("Paylaş", "Share")];
        let width_of = |ui: &egui::Ui, l: &str| {
            ui.painter()
                .layout_no_wrap(l.to_owned(), theme::bold(12.0), p.text)
                .size()
                .x
                + 34.0
                + 8.0
        };
        let total: f32 = labels.iter().map(|l| width_of(ui, l)).sum::<f32>() + 36.0;
        let mut bx = row.right() - total;
        let by = row.center().y - 13.0;
        if small_btn(
            ui,
            &mut bx,
            by,
            Icon::Viz,
            labels[0],
            false,
            ui.id().with("p_station"),
        )
        .on_hover_text(t!(
            "Bu sanatçıya benzer parçalardan bir akış çal",
            "Play a stream of tracks like this artist's"
        ))
        .clicked()
        {
            acts.push(Act::Station);
        }
        if small_btn(
            ui,
            &mut bx,
            by,
            Icon::Person,
            labels[1],
            follows,
            ui.id().with("p_follow"),
        )
        .on_hover_text(t!(
            "Yeni parçaları Akış'a düşer; hesap gerekmez",
            "New tracks land in your Feed; no account needed"
        ))
        .clicked()
        {
            if let Some(id) = self.page.user {
                acts.push(Act::Follow(Artist {
                    id,
                    name: self.page.title.clone(),
                    avatar: self
                        .page
                        .art
                        .as_ref()
                        .map(|u| u.replacen("-t500x500.", "-large.", 1)),
                    url: self.page.link.clone(),
                }));
            }
        }
        if small_btn(
            ui,
            &mut bx,
            by,
            Icon::Share,
            labels[2],
            false,
            ui.id().with("p_share"),
        )
        .on_hover_text(t!("Bağlantıyı kopyala", "Copy link"))
        .clicked()
        {
            acts.push(Act::Copy(self.page.link.clone().unwrap_or_default()));
        }
        let more = small_btn(ui, &mut bx, by, Icon::More, "", false, ui.id().with("p_more"));
        let popup = ui.id().with("p_more_pop");
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let link = self.page.link.clone();
        let tracks: Vec<Track> = self
            .page
            .tracks
            .iter()
            .filter(|t| t.is_playable())
            .cloned()
            .collect();
        egui::popup_below_widget(ui, popup, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(230.0);
            // dar pencerede gizlenen sekmeler de burada
            for tab in TABS {
                if tab != cur && ui.button(tab_name(tab)).clicked() {
                    acts.push(Act::ProfTab(tab));
                }
            }
            ui.separator();
            if ui.button(t!("SoundCloud'da aç", "Open on SoundCloud")).clicked() {
                acts.push(Act::Open(link.clone(), t!("Sayfayı görmek", "view the page")));
            }
            if !tracks.is_empty() {
                if ui
                    .button(t!("Görünen parçaları sıraya ekle", "Add shown tracks to queue"))
                    .clicked()
                {
                    for t in &tracks {
                        acts.push(Act::AddQueue(t.clone()));
                    }
                }
                if ui
                    .button(t!(
                        "Görünen parçaları listeme kaydet",
                        "Save shown tracks as a playlist"
                    ))
                    .clicked()
                {
                    acts.push(Act::NewLocal(tracks.clone()));
                }
            }
        });
        let y = row.bottom();
        ui.painter().line_segment(
            [pos2(row.left(), y), pos2(row.right(), y)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
    }

    /// Ana sütun; sona yaklaşıldıysa true
    fn profile_main(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) -> bool {
        let p = theme::p();
        let tab = self.page.prof_tab;
        let near_end;
        if tab == ProfileTab::All {
            let spot = self
                .page
                .profile
                .as_ref()
                .map(|p| p.spotlight.clone())
                .unwrap_or_default();
            if !spot.is_empty() {
                self.section_head(ui, t!("Öne çıkanlar", "Spotlight"), None);
                for i in 0..spot.len() {
                    self.sound_card(ui, &spot, i, false, acts);
                    ui.add_space(26.0);
                }
                if !self.page.tracks.is_empty() {
                    self.section_head(ui, t!("Parçalar", "Tracks"), None);
                }
            }
        }
        if tab.is_tracks() {
            let list = self.page.tracks.clone();
            for i in 0..list.len() {
                self.sound_card(ui, &list, i, tab == ProfileTab::Reposts, acts);
                ui.add_space(26.0);
            }
            let (end, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
            near_end = !list.is_empty() && ui.is_rect_visible(end.expand(600.0));
        } else {
            let list: Vec<Entry> = self.page.entries.clone();
            near_end = self.grid(ui, vec2(CARD, CARD + 50.0), list.len(), |s, ui, r, i| {
                s.entry_card(ui, r, &list[i], acts)
            });
        }
        if self.searching {
            ui.add_space(10.0);
            ui.vertical_centered(|ui| ui.spinner());
        } else if self.page.tracks.is_empty() && self.page.entries.is_empty() {
            let msg = match tab {
                ProfileTab::Albums => t!("Albüm yok.", "No albums."),
                ProfileTab::Playlists => t!("Playlist yok.", "No playlists."),
                ProfileTab::Reposts => t!("Repost yok.", "No reposts."),
                ProfileTab::Likes => t!("Beğenisi yok ya da gizli.", "No likes, or they're hidden."),
                _ => t!("Henüz parça yok.", "No tracks yet."),
            };
            ui.label(RichText::new(msg).size(15.0).color(p.secondary));
        }
        near_end
    }

    /// Sağ sütun: takipçi/takip/parça sayıları, açıklama, bağlantılar
    fn profile_side(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let Some(prof) = self.page.profile.clone() else {
            ui.spinner();
            return;
        };
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        let cw = row.width() / 3.0;
        for (k, (label, n)) in [
            (t!("Takipçi", "Followers"), prof.followers),
            (t!("Takip", "Following"), prof.followings),
            (t!("Parça", "Tracks"), prof.tracks),
        ]
        .into_iter()
        .enumerate()
        {
            let x = row.left() + k as f32 * cw;
            ui.painter().text(
                pos2(x, row.top()),
                egui::Align2::LEFT_TOP,
                label,
                theme::bold(13.0),
                p.secondary,
            );
            ui.painter().text(
                pos2(x, row.top() + 20.0),
                egui::Align2::LEFT_TOP,
                fmt_count(n),
                theme::bold(28.0),
                p.text,
            );
        }
        ui.add_space(18.0);
        if !prof.description.is_empty() {
            let mut text = prof.description.clone();
            let open = ui.data(|d| d.get_temp::<bool>(ui.id().with("desc_open")).unwrap_or(false));
            let long = text.chars().count() > 400;
            if long && !open {
                text = text.chars().take(400).collect::<String>() + "…";
            }
            ui.add(egui::Label::new(RichText::new(text).size(13.0).color(p.text)).wrap());
            if long {
                let l = if open {
                    t!("Daha az göster", "Show less")
                } else {
                    t!("Devamını göster", "Show more")
                };
                if ui
                    .add(egui::Label::new(RichText::new(l).size(12.0).color(p.accent)).sense(Sense::click()))
                    .clicked()
                {
                    ui.data_mut(|d| d.insert_temp(ui.id().with("desc_open"), !open));
                }
            }
            ui.add_space(16.0);
        }
        for (title, url) in &prof.links {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
            let c = if resp.hovered() { p.text } else { p.secondary };
            icons::paint(
                ui.painter(),
                Icon::Forward,
                Rect::from_center_size(pos2(r.left() + 7.0, r.center().y), vec2(10.0, 10.0)),
                c,
            );
            let g = one_line(ui, &title.to_uppercase(), theme::bold(13.0), c, r.width() - 24.0);
            ui.painter()
                .galley(pos2(r.left() + 22.0, r.center().y - g.size().y / 2.0), g, c);
            if resp
                .on_hover_text(url)
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                acts.push(Act::Url(url.clone()));
            }
        }
        // son beğendikleri; başlık Beğeniler sekmesini açar
        if !prof.recent_likes.is_empty() {
            ui.add_space(22.0);
            let title = if prof.likes > 0 {
                tf!("{} BEĞENİ", "{} LIKES", fmt_count(prof.likes))
            } else {
                t!("BEĞENDİKLERİ", "LIKES").to_owned()
            };
            let all = Some(t!("Tümünü gör", "View all")).filter(|_| self.page.prof_tab != ProfileTab::Likes);
            if super::pages::side_head(ui, &title, all) {
                acts.push(Act::ProfTab(ProfileTab::Likes));
            }
            for i in 0..prof.recent_likes.len() {
                self.side_track(ui, &prof.recent_likes, i, acts);
            }
        }
    }
}
