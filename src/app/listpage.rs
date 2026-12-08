//! Rust, app/listpage.rs, playlist/sanatçı/bağlantı sayfası (SoundCloud başlık bandı + parça satırları) ve arama sayfası

use super::pages::{black_box, small_btn, track_menu_items, Act};
use super::widgets::{self, one_line};
use super::{App, ArtKind, SearchKind};
use crate::icons::{self, Icon};
use crate::sc::{Entry, EntryKind, Track};
use crate::theme;
use crate::util::{fmt_count, fmt_time};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense};

const BANNER_H: f32 = 280.0;
const ACTIONS_H: f32 = 64.0;

impl App {
    pub(super) fn list_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let row_h = if self.settings.compact { 32.0 } else { 46.0 };
        let filter = self.page.filter.to_lowercase();
        let idx: Vec<usize> = (0..self.page.tracks.len())
            .filter(|&i| {
                let t = &self.page.tracks[i];
                filter.is_empty()
                    || t.title().to_lowercase().contains(&filter)
                    || t.artist().to_lowercase().contains(&filter)
            })
            .collect();
        let top_h = 16.0 + BANNER_H + ACTIONS_H;
        let total = top_h + idx.len() as f32 * row_h + 90.0;
        let mut near_end = false;
        let mut sa = egui::ScrollArea::vertical()
            .id_salt(("list", self.back_stack.len()))
            .auto_shrink(false);
        if std::mem::take(&mut self.scroll_reset) {
            sa = sa.vertical_scroll_offset(0.0);
        }
        sa.show_viewport(ui, |ui, viewport| {
            ui.set_height(total);
            let origin = ui.max_rect().min;
            let w = ui.max_rect().width();
            let banner = Rect::from_min_size(origin + vec2(0.0, 16.0), vec2(w, BANNER_H));
            if viewport.min.y < 16.0 + BANNER_H {
                self.list_banner(ui, banner);
            }
            let ar = Rect::from_min_size(pos2(origin.x, banner.bottom()), vec2(w, ACTIONS_H));
            self.list_actions(ui, ar, acts);
            let first = (((viewport.min.y - top_h) / row_h).floor().max(0.0)) as usize;
            let last = (((viewport.max.y - top_h) / row_h).ceil().max(0.0) as usize).min(idx.len());
            let list = &self.page.tracks.clone();
            for (n, &i) in idx.iter().enumerate().take(last).skip(first) {
                let r = Rect::from_min_size(origin + vec2(0.0, top_h + n as f32 * row_h), vec2(w, row_h));
                self.list_row(ui, r, list, n, i, acts);
            }
            near_end = last + 8 >= idx.len() && filter.is_empty();
            let y = top_h + idx.len() as f32 * row_h + 24.0;
            if self.searching {
                ui.put(
                    Rect::from_center_size(origin + vec2(w / 2.0, y), vec2(24.0, 24.0)),
                    egui::Spinner::new(),
                );
            } else if idx.is_empty() {
                let msg = if filter.is_empty() {
                    t!("Burada parça yok", "No tracks here")
                } else {
                    t!("Eşleşen parça yok", "No matching tracks")
                };
                ui.painter().text(
                    origin + vec2(w / 2.0, y),
                    Align2::CENTER_TOP,
                    msg,
                    theme::regular(15.0),
                    p.secondary,
                );
            }
        });
        if near_end {
            self.load_more();
        }
    }

    /// SoundCloud başlık bandı: renk geçişi, turuncu oynat, siyah kutulu başlık, sağda kapak
    fn list_banner(&mut self, ui: &mut egui::Ui, r: Rect) {
        let url = self
            .page
            .art
            .clone()
            .or_else(|| self.page.tracks.first().and_then(|t| t.art_url("t500x500")));
        let seed = self
            .page
            .title
            .bytes()
            .fold(5u64, |a, b| a.wrapping_mul(33).wrapping_add(b as u64));
        let tint = url
            .as_deref()
            .and_then(|u| self.art_tint(u))
            .filter(|_| self.settings.art_color)
            .unwrap_or_else(|| widgets::placeholder(seed));
        widgets::dgradient(
            ui.painter(),
            r,
            theme::darken(tint, 0.85),
            theme::darken(tint, 0.35),
        );
        let round = self.page.art_kind == ArtKind::Round;
        let art_s = r.height() - 40.0;
        let art = Rect::from_min_size(pos2(r.right() - art_s - 20.0, r.top() + 20.0), vec2(art_s, art_s));
        let tex = url.as_deref().and_then(|u| self.art_tex(u));
        widgets::art(ui, art, tex, seed, 0.0, round);

        // oynat
        let pc = pos2(r.left() + 50.0, r.top() + 50.0);
        let presp = ui.interact(
            Rect::from_center_size(pc, vec2(60.0, 60.0)),
            ui.id().with("banner_play"),
            Sense::click(),
        );
        ui.painter()
            .circle_filled(pc, if presp.hovered() { 31.0 } else { 30.0 }, theme::p().accent);
        let playing_page = self.queue_is_page() && self.is_playing();
        let icon = if playing_page { Icon::Pause } else { Icon::Play };
        icons::paint(
            ui.painter(),
            icon,
            Rect::from_center_size(
                pc + vec2(if playing_page { 0.0 } else { 3.0 }, 0.0),
                vec2(20.0, 24.0),
            ),
            Color32::WHITE,
        );
        if presp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.play_page_all();
        }
        // başlık kutuları
        let tx = pc.x + 44.0;
        let max_w = (art.left() - tx - 30.0).max(120.0);
        let label = if self.page.label.is_empty() {
            "SoundCloud".to_owned()
        } else {
            self.page.label.clone()
        };
        black_box(
            ui,
            pos2(tx, r.top() + 22.0),
            label,
            theme::regular(15.0),
            Color32::from_gray(200),
        );
        let mut size = 26.0;
        let mut g = one_line(
            ui,
            &self.page.title,
            theme::bold(size),
            Color32::WHITE,
            max_w - 14.0,
        );
        while g.elided && size > 16.0 {
            size -= 2.0;
            g = one_line(
                ui,
                &self.page.title,
                theme::bold(size),
                Color32::WHITE,
                max_w - 14.0,
            );
        }
        let br = Rect::from_min_size(pos2(tx, r.top() + 58.0), g.size() + vec2(14.0, 10.0));
        ui.painter().rect_filled(br, 0.0, Color32::from_black_alpha(225));
        ui.painter().galley(br.min + vec2(7.0, 5.0), g, Color32::WHITE);
        // alt sol: parça sayısı ve süre
        let n = self.page.tracks.len();
        let total: u64 = self.page.tracks.iter().map(Track::duration_ms).sum();
        if n > 0 {
            let more = if self.page.more.is_some() { "+" } else { "" };
            let meta = tf!(
                "{}{} parça · {}",
                "{}{} tracks · {}",
                n,
                more,
                long_duration(total)
            );
            let g = ui
                .painter()
                .layout_no_wrap(meta, theme::regular(13.0), Color32::WHITE);
            let mr = Rect::from_min_size(
                pos2(r.left() + 20.0, r.bottom() - 20.0 - g.size().y - 10.0),
                g.size() + vec2(14.0, 10.0),
            );
            ui.painter().rect_filled(mr, 0.0, Color32::from_black_alpha(200));
            ui.painter().galley(mr.min + vec2(7.0, 5.0), g, Color32::WHITE);
        }
    }

    fn list_actions(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Act>) {
        let p = theme::p();
        let y = r.top() + 18.0;
        let mut x = r.left();
        let link = self.page.link.clone();
        let is_artist = self.page.art_kind == ArtKind::Round;
        let (like_icon, like_tip, like_what) = if is_artist {
            (
                Icon::Person,
                t!("SoundCloud'da takip et", "Follow on SoundCloud"),
                t!("Takip etmek", "follow"),
            )
        } else {
            (
                Icon::Heart,
                t!("SoundCloud'da beğen", "Like on SoundCloud"),
                t!("Beğenmek", "like it"),
            )
        };
        if let Some(lid) = self.page.local {
            if small_btn(
                ui,
                &mut x,
                y,
                Icon::More,
                t!("Yeniden adlandır", "Rename"),
                false,
                ui.id().with("la_ren"),
            )
            .clicked()
            {
                acts.push(Act::RenameLocal(lid));
            }
            if small_btn(
                ui,
                &mut x,
                y,
                Icon::Close,
                t!("Sil", "Delete"),
                false,
                ui.id().with("la_del"),
            )
            .clicked()
            {
                acts.push(Act::DeleteLocal(lid));
            }
        } else {
            if small_btn(
                ui,
                &mut x,
                y,
                like_icon,
                if is_artist {
                    t!("Takip et", "Follow")
                } else {
                    t!("Beğen", "Like")
                },
                false,
                ui.id().with("la_like"),
            )
            .on_hover_text(like_tip)
            .clicked()
            {
                acts.push(Act::Open(link.clone(), like_what));
            }
        }
        if small_btn(
            ui,
            &mut x,
            y,
            Icon::Share,
            t!("Bağlantıyı kopyala", "Copy link"),
            false,
            ui.id().with("la_copy"),
        )
        .clicked()
        {
            acts.push(Act::Copy(link.clone().unwrap_or_else(|| self.page.title.clone())));
        }
        if small_btn(
            ui,
            &mut x,
            y,
            Icon::Queue,
            t!("Sıraya ekle", "Add to queue"),
            false,
            ui.id().with("la_queue"),
        )
        .clicked()
        {
            let tracks: Vec<Track> = self
                .page
                .tracks
                .iter()
                .filter(|t| t.is_playable())
                .cloned()
                .collect();
            std::sync::Arc::make_mut(&mut self.queue).extend(tracks);
            self.notify(t!("Sıraya eklendi", "Added to queue"), false);
        }
        if small_btn(
            ui,
            &mut x,
            y,
            Icon::Shuffle,
            t!("Karıştır", "Shuffle"),
            self.shuffle,
            ui.id().with("la_shuf"),
        )
        .clicked()
        {
            self.shuffle = !self.shuffle;
            self.save_settings();
        }
        if self.page.local.is_none()
            && !self.page.tracks.is_empty()
            && small_btn(
                ui,
                &mut x,
                y,
                Icon::Plus,
                t!("Yerel listeye kaydet", "Save as local playlist"),
                false,
                ui.id().with("la_save"),
            )
            .on_hover_text(t!(
                "Bu sayfadaki parçalarla yeni bir yerel liste oluşturur",
                "Creates a local playlist with the tracks on this page"
            ))
            .clicked()
        {
            let tracks: Vec<Track> = self
                .page
                .tracks
                .iter()
                .filter(|t| t.is_playable())
                .cloned()
                .collect();
            acts.push(Act::NewLocal(tracks));
        }
        if link.is_some()
            && small_btn(
                ui,
                &mut x,
                y,
                Icon::Forward,
                t!("SoundCloud'da aç", "Open on SoundCloud"),
                false,
                ui.id().with("la_open"),
            )
            .clicked()
        {
            acts.push(Act::Open(link, t!("Sayfayı görmek", "view the page")));
        }
        // süzgeç
        let fr = Rect::from_min_size(pos2(r.right() - 220.0, y - 2.0), vec2(220.0, 30.0));
        ui.painter().rect_filled(fr, 3.0, p.surface);
        ui.painter()
            .rect_stroke(fr, 3.0, egui::Stroke::new(1.0_f32, p.outline));
        icons::paint(
            ui.painter(),
            Icon::Search,
            Rect::from_center_size(pos2(fr.left() + 15.0, fr.center().y), vec2(12.0, 12.0)),
            p.secondary,
        );
        ui.put(
            Rect::from_min_max(
                pos2(fr.left() + 30.0, fr.top() + 3.0),
                pos2(fr.right() - 8.0, fr.bottom() - 3.0),
            ),
            egui::TextEdit::singleline(&mut self.page.filter)
                .frame(false)
                .vertical_align(egui::Align::Center)
                .hint_text(t!("Süz", "Filter")),
        );
        let ly = r.bottom() - 1.0;
        ui.painter().line_segment(
            [pos2(r.left(), ly), pos2(r.right(), ly)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
    }

    /// SoundCloud playlist satırı: küçük kapak, sıra no, "sanatçı – başlık", dinlenme, süre
    fn list_row(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        list: &[Track],
        n: usize,
        i: usize,
        acts: &mut Vec<Act>,
    ) {
        let p = theme::p();
        let t = &list[i];
        let resp = ui.interact(r, ui.id().with(("lrow", i)), Sense::click());
        let is_cur = self.current_id() == Some(t.id) && self.queue_is_page();
        if resp.hovered() || is_cur {
            ui.painter()
                .rect_filled(r, 0.0, if resp.hovered() { p.surface } else { p.card });
        }
        let cy = r.center().y;
        let compact = self.settings.compact;
        let mut x = r.left() + 6.0;
        if !compact {
            let ar = Rect::from_min_size(pos2(x, cy - 15.0), vec2(30.0, 30.0));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, ar, tex, t.id, 0.0, false);
            if resp.hovered() && t.is_playable() {
                ui.painter().rect_filled(ar, 0.0, Color32::from_black_alpha(110));
                icons::paint(
                    ui.painter(),
                    if is_cur && self.is_playing() {
                        Icon::Pause
                    } else {
                        Icon::Play
                    },
                    ar.shrink(9.0),
                    Color32::WHITE,
                );
            }
            x = ar.right() + 12.0;
        }
        if is_cur && self.is_playing() && !resp.hovered() {
            widgets::eq_bars(
                ui.painter(),
                Rect::from_center_size(pos2(x + 10.0, cy), vec2(12.0, 12.0)),
                ui.input(|i| i.time),
                p.accent,
                true,
            );
        } else {
            ui.painter().text(
                pos2(x + 10.0, cy),
                Align2::CENTER_CENTER,
                (n + 1).to_string(),
                theme::bold(13.0),
                if is_cur { p.accent } else { p.secondary },
            );
        }
        x += 30.0;
        let right_w = 210.0;
        let tw = (r.right() - x - right_w).max(60.0);
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = tw;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let tc = if !t.is_playable() {
            p.faint
        } else if is_cur {
            p.accent
        } else {
            p.text
        };
        job.append(
            t.artist(),
            0.0,
            egui::TextFormat::simple(theme::regular(13.0), p.secondary),
        );
        job.append(
            " – ",
            0.0,
            egui::TextFormat::simple(theme::regular(13.0), p.secondary),
        );
        job.append(t.title(), 0.0, egui::TextFormat::simple(theme::regular(13.0), tc));
        if !t.is_playable() {
            job.append(
                if t.is_drm_only() { "  · DRM" } else { "  · —" },
                0.0,
                egui::TextFormat::simple(theme::regular(12.0), p.faint),
            );
        } else if t.is_preview() {
            job.append(
                &format!("  · {}", t!("önizleme", "preview")),
                0.0,
                egui::TextFormat::simple(theme::regular(12.0), p.faint),
            );
        }
        let g = ui.fonts(|f| f.layout_job(job));
        ui.painter().galley(pos2(x, cy - g.size().y / 2.0), g, tc);

        // sağ taraf
        let mut hit = false;
        let dur_x = r.right() - 8.0;
        ui.painter().text(
            pos2(dur_x, cy),
            Align2::RIGHT_CENTER,
            fmt_time(t.duration_ms()),
            theme::regular(12.0),
            p.secondary,
        );
        if resp.hovered() || self.liked.contains(&t.id) {
            let liked = self.liked.contains(&t.id);
            let hr = Rect::from_center_size(pos2(dur_x - 70.0, cy), vec2(22.0, 22.0));
            let h = widgets::hit_icon(
                ui,
                hr,
                ui.id().with(("lheart", i)),
                Icon::Heart,
                if liked { p.accent } else { p.secondary },
                if liked { p.accent } else { p.text },
            )
            .on_hover_text(t!("SoundCloud'da beğen", "Like on SoundCloud"));
            hit |= h.hovered();
            if h.clicked() {
                acts.push(Act::Open(t.permalink_url.clone(), t!("Beğenmek", "like it")));
            }
        }
        if resp.hovered() {
            let qr = Rect::from_center_size(pos2(dur_x - 96.0, cy), vec2(22.0, 22.0));
            let q = widgets::hit_icon(
                ui,
                qr,
                ui.id().with(("lqueue", i)),
                Icon::Queue,
                p.secondary,
                p.text,
            )
            .on_hover_text(t!("Sıraya ekle", "Add to queue"));
            hit |= q.hovered();
            if q.clicked() {
                acts.push(Act::AddQueue(t.clone()));
            }
        } else if let Some(pc) = t.playback_count {
            let g = ui
                .painter()
                .layout_no_wrap(fmt_count(pc), theme::regular(12.0), p.secondary);
            let gx = dur_x - 56.0 - g.size().x;
            icons::paint(
                ui.painter(),
                Icon::Play,
                Rect::from_center_size(pos2(gx - 9.0, cy), vec2(8.0, 9.0)),
                p.secondary,
            );
            ui.painter()
                .galley(pos2(gx, cy - g.size().y / 2.0), g, p.secondary);
        }
        let ly = r.bottom() - 0.5;
        ui.painter().line_segment(
            [pos2(r.left(), ly), pos2(r.right(), ly)],
            egui::Stroke::new(1.0_f32, p.outline.gamma_multiply(0.6)),
        );
        let tt = t.clone();
        let ln = self.local_names();
        let in_local = self.page.local;
        resp.context_menu(|ui| {
            ui.set_min_width(220.0);
            track_menu_items(ui, &tt, &ln, in_local, acts);
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !hit {
            acts.push(Act::PlayList(list.to_vec(), i));
        }
    }

    // ---------- arama ----------

    pub(super) fn search_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        ui.add_space(24.0);
        ui.label(
            RichText::new(tf!(
                "“{}” için arama sonuçları",
                "Search results for “{}”",
                self.page.search_q
            ))
            .font(theme::bold(22.0))
            .color(p.text),
        );
        ui.add_space(14.0);
        let y = ui.cursor().top();
        ui.painter().line_segment(
            [pos2(ui.max_rect().left(), y), pos2(ui.max_rect().right(), y)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
        ui.add_space(18.0);
        let mut switch: Option<SearchKind> = None;
        let mut near_end = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // sol süzgeç sütunu
            ui.vertical(|ui| {
                ui.set_width(200.0);
                for (kind, icon, name) in [
                    (SearchKind::Tracks, Icon::Play, t!("Parçalar", "Tracks")),
                    (SearchKind::People, Icon::Person, t!("Kişiler", "People")),
                    (
                        SearchKind::Playlists,
                        Icon::Library,
                        t!("Playlist'ler", "Playlists"),
                    ),
                ] {
                    let sel = self.page.search_kind == kind;
                    let (r, resp) = ui.allocate_exact_size(vec2(180.0, 36.0), Sense::click());
                    if sel {
                        ui.painter().rect_filled(r, 3.0, p.surface_hi);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, 3.0, p.surface);
                    }
                    let c = if sel { p.accent } else { p.text };
                    icons::paint(
                        ui.painter(),
                        icon,
                        Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(14.0, 14.0)),
                        c,
                    );
                    ui.painter().text(
                        pos2(r.left() + 36.0, r.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        theme::bold(14.0),
                        c,
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !sel {
                        switch = Some(kind);
                    }
                    ui.add_space(4.0);
                }
            });
            ui.add_space(30.0);
            ui.vertical(|ui| {
                let mut sa = egui::ScrollArea::vertical()
                    .id_salt(("search_scroll", self.page.search_kind as u8))
                    .auto_shrink(false);
                if std::mem::take(&mut self.scroll_reset) {
                    sa = sa.vertical_scroll_offset(0.0);
                }
                sa.show(ui, |ui| {
                    match self.page.search_kind {
                        SearchKind::Tracks => {
                            let list = self.page.tracks.clone();
                            for i in 0..list.len() {
                                self.sound_card(ui, &list, i, false, acts);
                                ui.add_space(26.0);
                            }
                            let (end, _) =
                                ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
                            near_end = !list.is_empty() && ui.is_rect_visible(end.expand(600.0));
                        }
                        SearchKind::People | SearchKind::Playlists => {
                            let list = self.page.entries.clone();
                            for e in &list {
                                self.search_entry_row(ui, e, acts);
                            }
                        }
                    }
                    let empty = self.page.tracks.is_empty() && self.page.entries.is_empty();
                    if self.searching {
                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| ui.spinner());
                    } else if empty {
                        ui.label(
                            RichText::new(t!("Sonuç bulunamadı.", "No results."))
                                .size(15.0)
                                .color(p.secondary),
                        );
                    }
                    ui.add_space(40.0);
                });
            });
        });
        if let Some(k) = switch {
            self.run_search(k);
        } else if near_end {
            self.load_more();
        }
    }

    fn search_entry_row(&mut self, ui: &mut egui::Ui, e: &Entry, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 140.0), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let user = matches!(e.kind, EntryKind::User(_));
        let art = Rect::from_min_size(r.min + vec2(0.0, 6.0), vec2(120.0, 120.0));
        let tex = e
            .art_url
            .as_deref()
            .map(|u| u.replacen("-t67x67.", "-t300x300.", 1))
            .and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, super::entry_id(e), 0.0, user);
        let x = art.right() + 20.0;
        let w = r.right() - x - 120.0;
        let tc = if resp.hovered() { p.accent } else { p.text };
        ui.painter().galley(
            pos2(x, art.top() + 8.0),
            one_line(ui, &e.title, theme::bold(18.0), tc, w),
            tc,
        );
        ui.painter().galley(
            pos2(x, art.top() + 36.0),
            one_line(ui, &e.subtitle, theme::regular(13.0), p.secondary, w),
            p.secondary,
        );
        if let EntryKind::User(uid) = e.kind {
            if self.follow_button(ui, pos2(x + 90.0, art.top() + 86.0), uid, e.url.clone(), acts) {
                return;
            }
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::OpenEntry(e.clone()));
        }
    }
}

fn long_duration(ms: u64) -> String {
    let mins = ms / 60_000;
    if mins >= 60 {
        tf!("{} sa {} dk", "{} hr {} min", mins / 60, mins % 60)
    } else {
        tf!("{} dk", "{} min", mins)
    }
}
