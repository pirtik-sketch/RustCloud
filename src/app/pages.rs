//! Rust, app/pages.rs, orta alan ve ortak parçalar — sayfa yönlendirme, raflar (carousel), parça kartları,
//! dalga formlu "ses kartı", sağ sütun, bildirim balonu, görselleştirici

use super::header::CONTENT_MAX;
use super::widgets::{self, one_line};
use super::{App, LibTab, View};
use crate::icons::{self, Icon};
use crate::sc::{Entry, EntryKind, Track};
use crate::theme;
use crate::util::{ago_parts, fmt_count, fmt_time, iso_to_unix};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Frame, Margin, Rect, RichText, Sense};

/// Çizim sırasında toplanıp sonra uygulanan işlemler (ödünç alma çakışmalarını önler)
pub(super) enum Act {
    PlayList(Vec<Track>, usize),
    Seek(f32),
    OpenEntry(Entry),
    Artist(Track),
    Copy(String),
    Open(Option<String>, &'static str),
    PlayNext(Track),
    AddQueue(Track),
    Lib(LibTab),
    Search(String),
    Login,
    AddLocal(u64, Track),
    NewLocal(Vec<Track>),
    RemoveLocal(u64, u64),
    OpenLocal(u64),
    RenameLocal(u64),
    DeleteLocal(u64),
    ProfTab(crate::sc::ProfileTab),
    Station,
    Url(String),
    OpenTrack(Track),
    PlayId(u64),
}

impl App {
    pub(super) fn central(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(p.bg))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let w = full.width().min(CONTENT_MAX);
                let col = Rect::from_min_max(
                    pos2(full.center().x - w / 2.0, full.top()),
                    pos2(full.center().x + w / 2.0, full.bottom()),
                );
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(col.shrink2(vec2(16.0, 0.0))));
                let mut acts = Vec::new();
                match self.page.view {
                    View::Home => self.home(&mut inner, &mut acts),
                    View::Feed => self.feed(&mut inner, &mut acts),
                    View::Library => self.library(&mut inner, &mut acts),
                    View::Tracks => self.list_page(&mut inner, &mut acts),
                    View::Search => self.search_page(&mut inner, &mut acts),
                    View::Settings => self.settings_page(&mut inner),
                    View::Visualizer => self.visualizer_page(&mut inner),
                    View::Profile => self.profile_page(&mut inner, &mut acts),
                    View::Track => self.track_page(&mut inner, &mut acts),
                    View::Stats => self.stats_page(&mut inner, &mut acts),
                }
                self.apply_acts(acts);
            });
    }

    pub(super) fn apply_acts(&mut self, acts: Vec<Act>) {
        for a in acts {
            match a {
                Act::PlayList(list, i) => self.play_list(list, i),
                Act::Seek(f) => self.seek_frac(f),
                Act::OpenEntry(e) => self.open_entry(e),
                Act::Artist(t) => self.open_artist_of(&t),
                Act::Copy(s) => self.copy(s),
                Act::Open(u, what) => self.open_on_soundcloud(u, what),
                Act::PlayNext(t) => self.play_next_track(t),
                Act::AddQueue(t) => self.add_to_queue(t),
                Act::Lib(tab) => self.open_lib_tab(tab),
                Act::Search(q) => {
                    self.query = q;
                    self.submit_search();
                }
                Act::Login => self.login_open = true,
                Act::ProfTab(tab) => self.load_profile_tab(tab),
                Act::Station => self.start_station(),
                Act::Url(u) => self.ctx.open_url(egui::OpenUrl::new_tab(u)),
                Act::OpenTrack(t) => self.open_track(t),
                Act::PlayId(id) => self.play_by_id(id),
                Act::AddLocal(id, t) => self.add_to_local(id, t),
                Act::NewLocal(tracks) => {
                    self.local_dialog = Some(super::LocalDialog::New {
                        name: String::new(),
                        tracks,
                    })
                }
                Act::RemoveLocal(id, tid) => self.remove_from_local(id, tid),
                Act::OpenLocal(id) => self.open_local(id),
                Act::RenameLocal(id) => {
                    if let Some(l) = self.locals.iter().find(|l| l.id == id) {
                        self.local_dialog = Some(super::LocalDialog::Rename {
                            id,
                            name: l.name.clone(),
                        });
                    }
                }
                Act::DeleteLocal(id) => {
                    if let Some(l) = self.locals.iter().find(|l| l.id == id) {
                        self.local_dialog = Some(super::LocalDialog::Delete {
                            id,
                            name: l.name.clone(),
                        });
                    }
                }
            }
        }
    }

    /// Bölüm başlığı; sağda isteğe bağlı "Tümünü gör" bağlantısı (tıklandıysa true)
    pub(super) fn section_head(&self, ui: &mut egui::Ui, title: &str, link: Option<&str>) -> bool {
        let p = theme::p();
        let mut clicked = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).font(theme::bold(22.0)).color(p.text));
            if let Some(l) = link {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add(
                        egui::Label::new(RichText::new(l).size(13.0).color(p.secondary))
                            .sense(Sense::click()),
                    );
                    clicked = r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                });
            }
        });
        ui.add_space(10.0);
        clicked
    }

    /// Yatay raf: kaydırılabilir, sağ/sol oklu. `draw(self, ui, rect, i)` her kartı çizer.
    pub(super) fn carousel(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        card: egui::Vec2,
        n: usize,
        mut draw: impl FnMut(&mut Self, &mut egui::Ui, Rect, usize),
    ) {
        let p = theme::p();
        let sid = ui.id().with(id);
        let mut sa = egui::ScrollArea::horizontal()
            .id_salt(sid)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, true]);
        if let Some(off) = self.carousel_jump.remove(&sid) {
            sa = sa.horizontal_scroll_offset(off);
        }
        let out = sa.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                for i in 0..n {
                    let (r, _) = ui.allocate_exact_size(card, Sense::hover());
                    if ui.is_rect_visible(r) {
                        draw(self, ui, r, i);
                    }
                }
            });
        });
        let view = out.inner_rect;
        let off = out.state.offset.x;
        let max = (out.content_size.x - view.width()).max(0.0);
        let art_mid = view.top() + card.x / 2.0;
        for (dir, show) in [(-1.0f32, off > 1.0), (1.0, off < max - 1.0)] {
            if !show {
                continue;
            }
            let c = if dir < 0.0 {
                pos2(view.left() + 18.0, art_mid)
            } else {
                pos2(view.right() - 18.0, art_mid)
            };
            let r = Rect::from_center_size(c, vec2(34.0, 34.0));
            let resp = ui
                .interact(r, sid.with(("arrow", dir as i32)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter()
                .circle_filled(c, 17.0, if resp.hovered() { p.surface_hi } else { p.surface });
            ui.painter()
                .circle_stroke(c, 17.0, egui::Stroke::new(1.0_f32, p.outline));
            icons::paint(
                ui.painter(),
                if dir < 0.0 { Icon::Back } else { Icon::Forward },
                r.shrink(11.0),
                p.text,
            );
            if resp.clicked() {
                let step = view.width() * 0.8;
                self.carousel_jump.insert(sid, (off + dir * step).clamp(0.0, max));
            }
        }
        ui.add_space(26.0);
    }

    /// Kare parça kartı: kapak + üstüne gelince oynat düğmesi, başlık, sanatçı
    pub(super) fn track_card(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        list: &[Track],
        i: usize,
        acts: &mut Vec<Act>,
    ) {
        let p = theme::p();
        let t = &list[i];
        let art = Rect::from_min_size(r.min, vec2(r.width(), r.width()));
        let resp = ui.interact(art, ui.id().with(("card", t.id, i)), Sense::click());
        let tex = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 2.0, false);
        let is_cur = self.current_id() == Some(t.id);
        if resp.hovered() || is_cur {
            ui.painter().rect_filled(
                art,
                2.0,
                Color32::from_black_alpha(if resp.hovered() { 90 } else { 40 }),
            );
            let c = art.center();
            ui.painter().circle_filled(c, 26.0, p.accent);
            let icon = if is_cur && self.is_playing() {
                Icon::Pause
            } else {
                Icon::Play
            };
            let nudge = if icon == Icon::Play { 2.0 } else { 0.0 };
            icons::paint(
                ui.painter(),
                icon,
                Rect::from_center_size(c + vec2(nudge, 0.0), vec2(18.0, 20.0)),
                Color32::WHITE,
            );
        }
        let tt = t.clone();
        let ln = self.local_names();
        resp.context_menu(|ui| {
            ui.set_min_width(220.0);
            track_menu_items(ui, &tt, &ln, None, acts);
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::PlayList(list.to_vec(), i));
        }
        let tc = if is_cur {
            p.accent
        } else if t.is_playable() {
            p.text
        } else {
            p.faint
        };
        let tg = one_line(ui, t.title(), theme::bold(14.0), tc, r.width());
        let title_rect = Rect::from_min_size(pos2(r.left(), art.bottom() + 8.0), tg.size());
        ui.painter().galley(title_rect.min, tg, tc);
        if ui
            .interact(title_rect, ui.id().with(("card_title", t.id, i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            acts.push(Act::OpenTrack(t.clone()));
        }
        let ag = one_line(ui, t.artist(), theme::regular(13.0), p.secondary, r.width());
        let ar = Rect::from_min_size(pos2(r.left(), art.bottom() + 28.0), ag.size());
        ui.painter().galley(ar.min, ag, p.secondary);
        let a = ui.interact(ar, ui.id().with(("card_artist", t.id, i)), Sense::click());
        if a.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::Artist(t.clone()));
        }
    }

    /// Playlist (kare) ya da kişi (yuvarlak) kartı
    pub(super) fn entry_card(&mut self, ui: &mut egui::Ui, r: Rect, e: &Entry, acts: &mut Vec<Act>) {
        let p = theme::p();
        let round = matches!(e.kind, EntryKind::User(_));
        let art = Rect::from_min_size(r.min, vec2(r.width(), r.width()));
        let resp = ui.interact(r, ui.id().with(("entry", super::entry_id(e))), Sense::click());
        let tex = e
            .art_url
            .as_deref()
            .map(|u| u.replacen("-t67x67.", "-t300x300.", 1))
            .and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, super::entry_id(e), 2.0, round);
        if resp.hovered() && !round {
            ui.painter().rect_filled(art, 2.0, Color32::from_black_alpha(70));
        }
        let tg = one_line(ui, &e.title, theme::bold(14.0), p.text, r.width());
        let tx = if round {
            r.center().x - tg.size().x / 2.0
        } else {
            r.left()
        };
        ui.painter().galley(pos2(tx, art.bottom() + 8.0), tg, p.text);
        let sub = if round {
            e.subtitle.split(" · ").next().unwrap_or("").to_owned()
        } else {
            e.subtitle.clone()
        };
        let sg = one_line(ui, &sub, theme::regular(12.0), p.secondary, r.width());
        let sx = if round {
            r.center().x - sg.size().x / 2.0
        } else {
            r.left()
        };
        ui.painter()
            .galley(pos2(sx, art.bottom() + 28.0), sg, p.secondary);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::OpenEntry(e.clone()));
        }
    }

    /// Dalga formu: oynatma ilerlemesi vurgu renginde, alt yansıma soluk. Tıklanınca Some(0..1)
    pub(super) fn waveform_widget(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        t: &Track,
        id: egui::Id,
    ) -> Option<f32> {
        let p = theme::p();
        let is_cur = self.current_id() == Some(t.id);
        let own = if is_cur {
            self.wave
                .as_ref()
                .filter(|(w, _)| *w == t.id)
                .map(|(_, s)| s.clone())
        } else {
            None
        };
        let samples = own.or_else(|| self.card_wave(t));
        let resp = ui
            .interact(r, id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let dur = t.duration_ms().max(1);
        let play_f = if is_cur {
            self.pos_ms() as f32 / dur as f32
        } else {
            0.0
        };
        let hover_f = resp
            .hover_pos()
            .map(|hp| ((hp.x - r.left()) / r.width()).clamp(0.0, 1.0));
        let (bar, gap) = (2.0, 1.0);
        let n = ((r.width() + gap) / (bar + gap)).floor().max(1.0) as usize;
        let base = r.top() + r.height() * 0.7;
        let idle = if p.dark {
            Color32::from_gray(110)
        } else {
            Color32::from_gray(150)
        };
        for i in 0..n {
            let x = r.left() + i as f32 * (bar + gap);
            let f = (i as f32 + 0.5) / n as f32;
            let amp = match &samples {
                Some(s) if !s.is_empty() => {
                    let a = i * s.len() / n;
                    let b = ((i + 1) * s.len() / n).clamp(a + 1, s.len());
                    s[a..b].iter().copied().fold(0.0f32, f32::max)
                }
                _ => 0.08,
            }
            .max(0.04);
            let col = if f <= play_f {
                p.accent
            } else if hover_f.is_some_and(|h| f <= h) && is_cur {
                theme::mix(p.accent, idle, 0.5)
            } else {
                idle
            };
            let up = amp * r.height() * 0.7;
            let down = amp * r.height() * 0.3;
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(x, base - up), pos2(x + bar, base - 1.0)),
                0.0,
                col,
            );
            ui.painter().rect_filled(
                Rect::from_min_max(pos2(x, base), pos2(x + bar, base + down)),
                0.0,
                col.gamma_multiply(0.4),
            );
        }
        let g = ui.painter().layout_no_wrap(
            fmt_time(t.duration_ms()),
            theme::regular(10.0),
            Color32::from_gray(230),
        );
        let tr = Rect::from_min_size(
            pos2(r.right() - g.size().x - 4.0, base - g.size().y - 2.0),
            g.size() + vec2(4.0, 2.0),
        );
        ui.painter().rect_filled(tr, 1.0, Color32::from_black_alpha(190));
        ui.painter()
            .galley(tr.min + vec2(2.0, 1.0), g, Color32::from_gray(230));
        if is_cur && self.pos_ms() > 0 {
            let g = ui
                .painter()
                .layout_no_wrap(fmt_time(self.pos_ms()), theme::regular(10.0), p.accent);
            let lr = Rect::from_min_size(pos2(r.left(), base - g.size().y - 2.0), g.size() + vec2(4.0, 2.0));
            ui.painter().rect_filled(lr, 1.0, Color32::from_black_alpha(190));
            ui.painter().galley(lr.min + vec2(2.0, 1.0), g, p.accent);
        }
        if resp.clicked() {
            hover_f
        } else {
            None
        }
    }

    /// SoundCloud'un akış/arama kartı: kapak, oynat, sanatçı/başlık, tür etiketi, dalga formu, sayaçlar
    pub(super) fn sound_card(
        &mut self,
        ui: &mut egui::Ui,
        list: &[Track],
        i: usize,
        with_header: bool,
        acts: &mut Vec<Act>,
    ) {
        let p = theme::p();
        let t = list[i].clone();
        let head_h = if with_header { 34.0 } else { 0.0 };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), head_h + 172.0), Sense::hover());
        if !ui.is_rect_visible(r) {
            return;
        }
        if with_header {
            let av = Rect::from_min_size(r.min + vec2(0.0, 2.0), vec2(24.0, 24.0));
            let url = t
                .user
                .as_ref()
                .and_then(|u| u.avatar_url.clone())
                .map(|u| u.replacen("-large.", "-t67x67.", 1));
            let tex = url.as_deref().and_then(|u| self.art_tex(u));
            widgets::art(ui, av, tex, t.id ^ 77, 0.0, true);
            let (who, verb) = match &t.reposted_by {
                Some(by) => (by.clone(), t!("yeniden paylaştı", "reposted a track").to_owned()),
                None => (
                    t.artist().to_owned(),
                    t!("bir parça paylaştı", "posted a track").to_owned(),
                ),
            };
            let when = t
                .posted_at
                .as_deref()
                .and_then(iso_to_unix)
                .map(|ts| ago_text(now_unix() - ts))
                .unwrap_or_default();
            let mut job = egui::text::LayoutJob::default();
            job.append(&who, 0.0, egui::TextFormat::simple(theme::bold(13.0), p.text));
            job.append(
                &format!(" {verb}"),
                0.0,
                egui::TextFormat::simple(theme::regular(13.0), p.secondary),
            );
            if !when.is_empty() {
                job.append(
                    &format!(" · {when}"),
                    0.0,
                    egui::TextFormat::simple(theme::regular(13.0), p.secondary),
                );
            }
            let g = ui.fonts(|f| f.layout_job(job));
            ui.painter().galley(
                pos2(av.right() + 10.0, av.center().y - g.size().y / 2.0),
                g,
                p.text,
            );
        }
        let top = r.top() + head_h;
        let art = Rect::from_min_size(pos2(r.left(), top), vec2(160.0, 160.0));
        let tex = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 0.0, false);
        let x = art.right() + 16.0;
        let is_cur = self.current_id() == Some(t.id);
        let pc = pos2(x + 20.0, top + 20.0);
        let presp = ui.interact(
            Rect::from_center_size(pc, vec2(40.0, 40.0)),
            ui.id().with(("sc_play", t.id, i)),
            Sense::click(),
        );
        ui.painter()
            .circle_filled(pc, if presp.hovered() { 21.0 } else { 20.0 }, p.accent);
        let icon = if is_cur && self.is_playing() {
            Icon::Pause
        } else {
            Icon::Play
        };
        icons::paint(
            ui.painter(),
            icon,
            Rect::from_center_size(
                pc + vec2(if icon == Icon::Play { 2.0 } else { 0.0 }, 0.0),
                vec2(13.0, 15.0),
            ),
            Color32::WHITE,
        );
        if presp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::PlayList(list.to_vec(), i));
        }
        let mut text_right = r.right();
        // başlıksız kartta SoundCloud gibi sağ üstte "4 yıl önce", altında tür etiketi
        let mut tag_y = top + 2.0;
        if !with_header {
            if let Some(ts) = t.created_at.as_deref().and_then(iso_to_unix) {
                let g =
                    ui.painter()
                        .layout_no_wrap(ago_text(now_unix() - ts), theme::regular(12.0), p.secondary);
                let gx = r.right() - g.size().x;
                text_right = text_right.min(gx - 10.0);
                ui.painter().galley(pos2(gx, top + 2.0), g, p.secondary);
                tag_y = top + 22.0;
            }
        }
        if let Some(g) = t.genre.as_deref().filter(|g| !g.trim().is_empty()) {
            let gl = ui
                .painter()
                .layout_no_wrap(format!("# {g}"), theme::regular(12.0), p.text);
            let gr = Rect::from_min_size(
                pos2(r.right() - gl.size().x - 16.0, tag_y),
                gl.size() + vec2(16.0, 8.0),
            );
            ui.painter().rect_filled(gr, 12.0, p.surface_hi);
            ui.painter().galley(gr.min + vec2(8.0, 4.0), gl, p.text);
            let gresp = ui.interact(gr, ui.id().with(("genre", t.id, i)), Sense::click());
            if gresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::Search(g.to_owned()));
            }
            text_right = text_right.min(gr.left() - 10.0);
        }
        let tw = (text_right - x - 52.0).max(40.0);
        let ag = one_line(ui, t.artist(), theme::regular(13.0), p.secondary, tw);
        let ar = Rect::from_min_size(pos2(x + 52.0, top + 2.0), ag.size());
        ui.painter().galley(ar.min, ag, p.secondary);
        if ui
            .interact(ar, ui.id().with(("sc_artist", t.id, i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            acts.push(Act::Artist(t.clone()));
        }
        let tc = if is_cur {
            p.accent
        } else if t.is_playable() {
            p.text
        } else {
            p.faint
        };
        let mut title = t.title().to_owned();
        if !t.is_playable() {
            title = format!(
                "{title}  ·  {}",
                if t.is_drm_only() {
                    "DRM"
                } else {
                    t!("çalınamaz", "not playable")
                }
            );
        } else if t.is_preview() {
            title = format!("{title}  ·  {}", t!("önizleme", "preview"));
        }
        let tg = one_line(ui, &title, theme::bold(15.0), tc, tw);
        let title_rect = Rect::from_min_size(pos2(x + 52.0, top + 20.0), tg.size());
        ui.painter().galley(title_rect.min, tg, tc);
        if ui
            .interact(title_rect, ui.id().with(("sc_title", t.id, i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Parça sayfası ve yorumlar", "Track page and comments"))
            .clicked()
        {
            acts.push(Act::OpenTrack(t.clone()));
        }
        let wr = Rect::from_min_max(pos2(x, top + 54.0), pos2(r.right(), top + 120.0));
        if let Some(f) = self.waveform_widget(ui, wr, &t, ui.id().with(("wave", t.id, i))) {
            if is_cur {
                acts.push(Act::Seek(f));
            } else {
                acts.push(Act::PlayList(list.to_vec(), i));
            }
        }
        let by = top + 136.0;
        let mut bx = x;
        let liked = self.liked.contains(&t.id);
        let likes = t.likes_count.map(fmt_count).unwrap_or_default();
        if small_btn(
            ui,
            &mut bx,
            by,
            Icon::Heart,
            &likes,
            liked,
            ui.id().with(("b_like", t.id, i)),
        )
        .on_hover_text(t!("SoundCloud'da beğen", "Like on SoundCloud"))
        .clicked()
        {
            acts.push(Act::Open(t.permalink_url.clone(), t!("Beğenmek", "like it")));
        }
        let reposts = t.reposts_count.map(fmt_count).unwrap_or_default();
        if small_btn(
            ui,
            &mut bx,
            by,
            Icon::Repost,
            &reposts,
            false,
            ui.id().with(("b_rep", t.id, i)),
        )
        .on_hover_text(t!("SoundCloud'da yeniden paylaş", "Repost on SoundCloud"))
        .clicked()
        {
            acts.push(Act::Open(
                t.permalink_url.clone(),
                t!("Yeniden paylaşmak", "repost it"),
            ));
        }
        if small_btn(
            ui,
            &mut bx,
            by,
            Icon::Share,
            "",
            false,
            ui.id().with(("b_share", t.id, i)),
        )
        .on_hover_text(t!("Bağlantıyı kopyala", "Copy link"))
        .clicked()
        {
            acts.push(Act::Copy(t.permalink_url.clone().unwrap_or_default()));
        }
        if small_btn(
            ui,
            &mut bx,
            by,
            Icon::Queue,
            "",
            false,
            ui.id().with(("b_queue", t.id, i)),
        )
        .on_hover_text(t!("Sıraya ekle", "Add to queue"))
        .clicked()
        {
            acts.push(Act::AddQueue(t.clone()));
        }
        let more = small_btn(
            ui,
            &mut bx,
            by,
            Icon::More,
            "",
            false,
            ui.id().with(("b_more", t.id, i)),
        );
        let popup = ui.id().with(("more_pop", t.id, i));
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let ln = self.local_names();
        egui::popup_below_widget(ui, popup, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(220.0);
            track_menu_items(ui, &t, &ln, None, acts);
        });
        let mut sx = r.right();
        for (icon, v) in [(Icon::Comment, t.comment_count), (Icon::Play, t.playback_count)] {
            let Some(v) = v else { continue };
            let g = ui
                .painter()
                .layout_no_wrap(fmt_count(v), theme::regular(12.0), p.secondary);
            sx -= g.size().x;
            ui.painter()
                .galley(pos2(sx, by + 13.0 - g.size().y / 2.0), g, p.secondary);
            sx -= 16.0;
            icons::paint(
                ui.painter(),
                icon,
                Rect::from_center_size(pos2(sx + 6.0, by + 13.0), vec2(10.0, 10.0)),
                p.secondary,
            );
            sx -= 14.0;
        }
    }

    /// Ana sayfa ve akıştaki sağ sütun
    pub(super) fn right_column(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        if self.me.is_none() {
            Frame::none()
                .fill(p.card)
                .rounding(4.0)
                .inner_margin(Margin::same(16.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(t!("Kitaplığını getir", "Bring your library"))
                            .font(theme::bold(16.0))
                            .color(p.text),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(t!(
                            "Beğenilerini, akışını ve playlist'lerini görmek için giriş yap.",
                            "Sign in to see your likes, feed and playlists."
                        ))
                        .size(13.0)
                        .color(p.secondary),
                    );
                    ui.add_space(10.0);
                    if widgets::pill(ui, t!("Giriş yap", "Sign in"), true).clicked() {
                        acts.push(Act::Login);
                    }
                });
            ui.add_space(20.0);
        } else {
            let n = self.liked.len().max(self.likes_preview.len());
            if side_head(
                ui,
                &tf!("{} BEĞENİ", "{} LIKES", fmt_count(n as u64)),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::Likes));
            }
            let likes: Vec<Track> = self.likes_preview.iter().take(3).cloned().collect();
            for i in 0..likes.len() {
                self.side_track(ui, &likes, i, acts);
            }
            ui.add_space(18.0);
            if !self.lib_artists.is_empty() {
                if side_head(
                    ui,
                    t!("TAKİP ETTİKLERİN", "FOLLOWING"),
                    Some(t!("Tümünü gör", "View all")),
                ) {
                    acts.push(Act::Lib(LibTab::Following));
                }
                let artists: Vec<Entry> = self.lib_artists.iter().take(3).cloned().collect();
                for e in &artists {
                    self.side_entry(ui, e, acts);
                }
                ui.add_space(18.0);
            }
        }
        if !self.history.is_empty() {
            if side_head(
                ui,
                t!("DİNLEME GEÇMİŞİ", "LISTENING HISTORY"),
                Some(t!("Tümünü gör", "View all")),
            ) {
                acts.push(Act::Lib(LibTab::History));
            }
            let hist: Vec<Track> = self.history.iter().take(3).cloned().collect();
            for i in 0..hist.len() {
                self.side_track(ui, &hist, i, acts);
            }
        }
    }

    pub(super) fn side_track(&mut self, ui: &mut egui::Ui, list: &[Track], i: usize, acts: &mut Vec<Act>) {
        let p = theme::p();
        let t = &list[i];
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::click());
        let art = Rect::from_min_size(pos2(r.left(), r.top() + 4.0), vec2(50.0, 50.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 0.0, false);
        if resp.hovered() {
            ui.painter().circle_filled(art.center(), 14.0, p.accent);
            icons::paint(
                ui.painter(),
                Icon::Play,
                Rect::from_center_size(art.center() + vec2(1.5, 0.0), vec2(9.0, 11.0)),
                Color32::WHITE,
            );
        }
        let x = art.right() + 12.0;
        let w = r.right() - x;
        ui.painter().galley(
            pos2(x, r.top() + 4.0),
            one_line(ui, t.artist(), theme::regular(12.0), p.secondary, w),
            p.secondary,
        );
        let tc = if self.current_id() == Some(t.id) {
            p.accent
        } else {
            p.text
        };
        ui.painter().galley(
            pos2(x, r.top() + 20.0),
            one_line(ui, t.title(), theme::bold(13.0), tc, w),
            tc,
        );
        let mut sx = x;
        for (icon, v) in [
            (Icon::Play, t.playback_count),
            (Icon::Heart, t.likes_count),
            (Icon::Repost, t.reposts_count),
        ] {
            let Some(v) = v else { continue };
            icons::paint(
                ui.painter(),
                icon,
                Rect::from_center_size(pos2(sx + 5.0, r.top() + 46.0), vec2(9.0, 9.0)),
                p.secondary,
            );
            let g = ui
                .painter()
                .layout_no_wrap(fmt_count(v), theme::regular(11.0), p.secondary);
            let gw = g.size().x;
            ui.painter()
                .galley(pos2(sx + 14.0, r.top() + 46.0 - g.size().y / 2.0), g, p.secondary);
            sx += gw + 28.0;
        }
        let tt = t.clone();
        let ln = self.local_names();
        resp.context_menu(|ui| {
            ui.set_min_width(220.0);
            track_menu_items(ui, &tt, &ln, None, acts);
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::PlayList(list.to_vec(), i));
        }
    }

    fn side_entry(&mut self, ui: &mut egui::Ui, e: &Entry, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
        let av = Rect::from_min_size(pos2(r.left(), r.top() + 6.0), vec2(48.0, 48.0));
        let tex = e.art_url.as_deref().and_then(|u| self.art_tex(u));
        widgets::art(ui, av, tex, super::entry_id(e), 0.0, true);
        let x = av.right() + 12.0;
        let w = r.right() - x - 100.0;
        ui.painter().galley(
            pos2(x, r.top() + 12.0),
            one_line(ui, &e.title, theme::bold(14.0), p.text, w),
            p.text,
        );
        ui.painter().galley(
            pos2(x, r.top() + 32.0),
            one_line(ui, &e.subtitle, theme::regular(12.0), p.secondary, w),
            p.secondary,
        );
        if let EntryKind::User(uid) = e.kind {
            if self.follow_button(ui, pos2(r.right(), r.center().y), uid, e.url.clone(), acts) {
                return;
            }
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::OpenEntry(e.clone()));
        }
    }

    /// SoundCloud tarzı "Takip et / Takiptesin" düğmesi; sağ kenarı `right_mid`. Tıklandıysa true.
    pub(super) fn follow_button(
        &mut self,
        ui: &mut egui::Ui,
        right_mid: egui::Pos2,
        uid: u64,
        url: Option<String>,
        acts: &mut Vec<Act>,
    ) -> bool {
        let p = theme::p();
        let follows = self.following.contains(&uid);
        let label = if follows {
            t!("Takiptesin", "Following")
        } else {
            t!("Takip et", "Follow")
        };
        let fg = if follows { p.accent } else { p.bg };
        let g = ui
            .painter()
            .layout_no_wrap(label.to_owned(), theme::bold(12.0), fg);
        let br = Rect::from_min_size(
            pos2(right_mid.x - g.size().x - 20.0, right_mid.y - 14.0),
            g.size() + vec2(20.0, 12.0),
        );
        let b = ui
            .interact(br, ui.id().with(("follow_btn", uid)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if follows {
            ui.painter()
                .rect_stroke(br, 3.0, egui::Stroke::new(1.0_f32, p.accent));
        } else {
            ui.painter()
                .rect_filled(br, 3.0, if b.hovered() { p.secondary } else { p.text });
        }
        ui.painter().galley(br.center() - g.size() / 2.0, g, fg);
        let b = b.on_hover_text(t!(
            "Profili SoundCloud'da açar",
            "Opens the profile on SoundCloud"
        ));
        if b.clicked() {
            acts.push(Act::Open(url, t!("Takip etmek", "follow")));
            return true;
        }
        false
    }

    /// Sağ altta kısa süreli bildirim
    pub(super) fn toast(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let Some((msg, is_err, _)) = self.notice.clone() else {
            return;
        };
        egui::Area::new(egui::Id::new("toast"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-20.0, -76.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                Frame::none()
                    .fill(if p.dark {
                        p.surface
                    } else {
                        Color32::from_rgb(51, 51, 51)
                    })
                    .rounding(4.0)
                    .inner_margin(Margin::symmetric(16.0, 10.0))
                    .shadow(egui::epaint::Shadow {
                        offset: vec2(0.0, 4.0),
                        blur: 12.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(80),
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        let c = if is_err {
                            Color32::from_rgb(255, 140, 120)
                        } else {
                            Color32::WHITE
                        };
                        if ui
                            .add(
                                egui::Label::new(RichText::new(msg).size(13.0).color(c))
                                    .sense(Sense::click()),
                            )
                            .clicked()
                        {
                            self.notice = None;
                        }
                    });
            });
    }

    // ---------- görselleştirici ----------

    pub(super) fn visualizer_page(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let r = ui.available_rect_before_wrap();
        ui.allocate_rect(r, Sense::hover());
        let bg = Rect::from_min_max(pos2(r.left() - 16.0, r.top()), pos2(r.right() + 16.0, r.bottom()));
        widgets::vgradient(
            ui.painter(),
            bg,
            theme::darken(p.accent, if p.dark { 0.25 } else { 0.9 }),
            p.bg,
        );
        let title = self
            .current()
            .map(|t| (t.title().to_owned(), t.artist().to_owned()));
        let spec = Rect::from_min_max(
            pos2(r.left() + 24.0, r.top() + 110.0),
            pos2(r.right() - 24.0, r.bottom() - 190.0),
        );
        if spec.height() > 40.0 {
            let bands = self.viz_bands.clone();
            widgets::draw_spectrum(ui.painter(), spec, &bands, p.accent, 6.0);
            let n = bands.len() as f32;
            let bw = ((spec.width() - 6.0 * (n - 1.0)) / n).max(1.0);
            let rh = spec.height() * 0.18;
            for (i, v) in bands.iter().enumerate() {
                let x = spec.left() + i as f32 * (bw + 6.0);
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        pos2(x, spec.bottom() + 4.0),
                        pos2(x + bw, spec.bottom() + 4.0 + v * rh),
                    ),
                    2.0,
                    p.accent.gamma_multiply(0.25),
                );
            }
        }
        let scope = Rect::from_min_max(
            pos2(r.left() + 24.0, r.bottom() - 150.0),
            pos2(r.right() - 24.0, r.bottom() - 40.0),
        );
        let samples = self.viz_scope.clone();
        widgets::draw_scope(
            ui.painter(),
            scope,
            &samples,
            theme::mix(p.accent, Color32::WHITE, 0.35),
            2.0,
        );
        match title {
            Some((t, a)) => {
                black_box(
                    ui,
                    pos2(r.left() + 24.0, r.top() + 24.0),
                    a,
                    theme::regular(15.0),
                    Color32::from_gray(200),
                );
                black_box(
                    ui,
                    pos2(r.left() + 24.0, r.top() + 56.0),
                    t,
                    theme::bold(24.0),
                    Color32::WHITE,
                );
            }
            None => {
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    t!("Bir şey çal, burada dans etsin", "Play something to see it dance"),
                    theme::regular(18.0),
                    p.secondary,
                );
            }
        }
    }
}

/// SoundCloud başlıklarındaki siyah kutulu yazı; kutunun dikdörtgenini döndürür
pub(super) fn black_box(
    ui: &egui::Ui,
    pos: egui::Pos2,
    text: String,
    font: egui::FontId,
    color: Color32,
) -> Rect {
    let g = ui.painter().layout_no_wrap(text, font, color);
    let br = Rect::from_min_size(pos, g.size() + vec2(14.0, 8.0));
    ui.painter().rect_filled(br, 0.0, Color32::from_black_alpha(225));
    ui.painter().galley(br.min + vec2(7.0, 4.0), g, color);
    br
}

/// Akış kartındaki küçük kutu düğme (ikon + sayı)
pub(super) fn small_btn(
    ui: &mut egui::Ui,
    x: &mut f32,
    y: f32,
    icon: Icon,
    label: &str,
    active: bool,
    id: egui::Id,
) -> egui::Response {
    let p = theme::p();
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::bold(12.0), p.text);
    let w = 28.0 + if label.is_empty() { 0.0 } else { g.size().x + 6.0 };
    let r = Rect::from_min_size(pos2(*x, y), vec2(w, 26.0));
    *x += w + 8.0;
    let resp = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_stroke(
        r,
        3.0,
        egui::Stroke::new(1.0_f32, if resp.hovered() { p.secondary } else { p.outline }),
    );
    let c = if active { p.accent } else { p.text };
    icons::paint(
        ui.painter(),
        icon,
        Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(12.0, 12.0)),
        c,
    );
    if !label.is_empty() {
        ui.painter()
            .galley(pos2(r.left() + 26.0, r.center().y - g.size().y / 2.0), g, c);
    }
    resp
}

fn side_head(ui: &mut egui::Ui, title: &str, link: Option<&str>) -> bool {
    let p = theme::p();
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::bold(12.0)).color(p.text));
        if let Some(l) = link {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add(
                    egui::Label::new(RichText::new(l).size(12.0).color(p.secondary)).sense(Sense::click()),
                );
                clicked = r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            });
        }
    });
    let y = ui.cursor().top();
    ui.painter().line_segment(
        [pos2(ui.max_rect().left(), y), pos2(ui.max_rect().right(), y)],
        egui::Stroke::new(1.0_f32, p.outline),
    );
    ui.add_space(8.0);
    clicked
}

/// Parça için menü öğeleri (sağ tık ve "…" menüsü)
/// `locals`: yerel listeler (kimlik, ad); `in_local`: satır bir yerel listedeyse o listenin kimliği
pub(super) fn track_menu_items(
    ui: &mut egui::Ui,
    t: &Track,
    locals: &[(u64, String)],
    in_local: Option<u64>,
    acts: &mut Vec<Act>,
) {
    if ui.button(t!("Sıradaki olarak çal", "Play next")).clicked() {
        acts.push(Act::PlayNext(t.clone()));
        ui.close_menu();
    }
    if ui.button(t!("Sıraya ekle", "Add to queue")).clicked() {
        acts.push(Act::AddQueue(t.clone()));
        ui.close_menu();
    }
    ui.menu_button(t!("Yerel listeye ekle", "Add to local playlist"), |ui| {
        ui.set_min_width(200.0);
        if ui.button(t!("+ Yeni liste…", "+ New playlist…")).clicked() {
            acts.push(Act::NewLocal(vec![t.clone()]));
            ui.close_menu();
        }
        if !locals.is_empty() {
            ui.separator();
        }
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (id, name) in locals {
                if Some(*id) != in_local && ui.button(name).clicked() {
                    acts.push(Act::AddLocal(*id, t.clone()));
                    ui.close_menu();
                }
            }
        });
    });
    if let Some(lid) = in_local {
        if ui
            .button(t!("Bu listeden çıkar", "Remove from this playlist"))
            .clicked()
        {
            acts.push(Act::RemoveLocal(lid, t.id));
            ui.close_menu();
        }
    }
    ui.separator();
    if ui
        .button(t!("Parça sayfası ve yorumlar", "Track page and comments"))
        .clicked()
    {
        acts.push(Act::OpenTrack(t.clone()));
        ui.close_menu();
    }
    if ui.button(t!("Sanatçıya git", "Go to artist")).clicked() {
        acts.push(Act::Artist(t.clone()));
        ui.close_menu();
    }
    ui.menu_button(t!("Kopyala", "Copy"), |ui| {
        if ui.button(t!("Şarkı bağlantısı", "Song link")).clicked() {
            acts.push(Act::Copy(t.permalink_url.clone().unwrap_or_default()));
            ui.close_menu();
        }
        if ui.button(t!("Şarkı adı", "Song title")).clicked() {
            acts.push(Act::Copy(t.title().to_owned()));
            ui.close_menu();
        }
        if ui.button(t!("Sanatçı", "Artist")).clicked() {
            acts.push(Act::Copy(t.artist().to_owned()));
            ui.close_menu();
        }
        if ui.button(t!("Sanatçı — Şarkı", "Artist — Song")).clicked() {
            acts.push(Act::Copy(format!("{} — {}", t.artist(), t.title())));
            ui.close_menu();
        }
    });
    ui.separator();
    if ui
        .button(t!(
            "Beğen / playlist'e ekle (SoundCloud'da)",
            "Like / add to playlist (on SoundCloud)"
        ))
        .clicked()
    {
        acts.push(Act::Open(t.permalink_url.clone(), t!("Beğenmek", "like it")));
        ui.close_menu();
    }
    if ui
        .button(t!(
            "Sanatçıyı takip et (SoundCloud'da)",
            "Follow artist (on SoundCloud)"
        ))
        .clicked()
    {
        acts.push(Act::Open(t.artist_url(), t!("Takip etmek", "follow")));
        ui.close_menu();
    }
}

pub(super) fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(super) fn ago_text(secs: i64) -> String {
    let (n, unit) = ago_parts(secs);
    match unit {
        0 => t!("az önce", "just now").to_owned(),
        1 => tf!("{} dakika önce", "{} min ago", n),
        2 => tf!("{} saat önce", "{} h ago", n),
        3 => tf!("{} gün önce", "{} days ago", n),
        4 => tf!("{} hafta önce", "{} weeks ago", n),
        5 => tf!("{} ay önce", "{} months ago", n),
        _ => tf!("{} yıl önce", "{} years ago", n),
    }
}
