//! Rust, app/trackpage.rs, parça sayfası — soundcloud.com düzeni: büyük bant, dalga formu ve üstünde zamanlı
//! yorum avatarları, eylem düğmeleri, sanatçı + açıklama, yorum listesi, sağda benzer parçalar.
//! Yorum yazmak SoundCloud'da (tarayıcıda) yapılır; uygulama yazma isteği göndermez.

use super::pages::{ago_text, black_box, like_tip, now_unix, small_btn, Act};
use super::widgets::{self, one_line};
use super::App;
use crate::icons::{self, Icon};
use crate::local::Artist;
use crate::sc::{Comment, EntryKind, Track};
use crate::theme;
use crate::util::{fmt_count, fmt_time, iso_to_unix};
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense};

const BANNER_H: f32 = 360.0;
const MAX_AVATARS: usize = 80;

fn avatar_small(c: &Comment) -> Option<String> {
    c.user
        .as_ref()
        .and_then(|u| u.avatar_url.clone())
        .map(|u| u.replacen("-large.", "-t67x67.", 1))
}

impl App {
    pub(super) fn track_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let Some(t) = self.page.track.as_deref().cloned() else {
            return;
        };
        let sa = self.page_scroll(("track", t.id));
        let mut near_end = false;
        let out = sa.show(ui, |ui| {
            ui.add_space(16.0);
            let (banner, _) = ui.allocate_exact_size(vec2(ui.available_width(), BANNER_H), Sense::hover());
            self.track_banner(ui, banner, &t, acts);
            ui.add_space(14.0);
            self.track_actions(ui, &t, acts);
            ui.add_space(22.0);
            self.columns(
                ui,
                acts,
                |s, ui, acts| near_end = s.track_main(ui, &t, acts),
                |s, ui, acts| s.track_side(ui, acts),
            );
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
        if near_end {
            self.load_more_comments();
        }
    }

    fn track_banner(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track, acts: &mut Vec<Act>) {
        let url = t.art_url("t500x500");
        let tint = url
            .as_deref()
            .and_then(|u| self.art_tint(u))
            .unwrap_or_else(|| widgets::placeholder(t.id));
        widgets::dgradient(
            ui.painter(),
            r,
            theme::darken(tint, 0.85),
            theme::darken(tint, 0.3),
        );
        let art_s = (r.height() - 40.0).min(r.width() * 0.32);
        let art = Rect::from_min_size(pos2(r.right() - art_s - 20.0, r.top() + 20.0), vec2(art_s, art_s));
        if !theme::p().classic {
            widgets::shadow(ui.painter(), art, 14.0, 34.0, 120);
        }
        let tex = url.as_deref().and_then(|u| self.art_tex(u));
        widgets::art(ui, art, tex, t.id, 0.0, false);

        // oynat
        let is_cur = self.is_current(t);
        let pc = pos2(r.left() + 50.0, r.top() + 50.0);
        let presp = ui.interact(
            Rect::from_center_size(pc, vec2(60.0, 60.0)),
            ui.id().with("tp_play"),
            Sense::click(),
        );
        ui.painter()
            .circle_filled(pc, if presp.hovered() { 31.0 } else { 30.0 }, theme::p().accent);
        let playing = is_cur && self.is_playing();
        icons::paint(
            ui.painter(),
            if playing { Icon::Pause } else { Icon::Play },
            Rect::from_center_size(pc + vec2(if playing { 0.0 } else { 3.0 }, 0.0), vec2(20.0, 24.0)),
            theme::p().on_accent,
        );
        if presp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            // parça + benzerleri sıra olur
            let mut list = vec![t.clone()];
            list.extend(self.page.tracks.iter().filter(|x| x.id != t.id).cloned());
            acts.push(Act::PlayList(list, 0));
        }

        // sağ üst: tarih + tür
        let text_right = art.left() - 20.0;
        let mut info_w = 0.0f32;
        if let Some(ts) = t.created_at.as_deref().and_then(iso_to_unix) {
            let g =
                ui.painter()
                    .layout_no_wrap(ago_text(now_unix() - ts), theme::regular(13.0), Color32::WHITE);
            info_w = g.size().x;
            let br = Rect::from_min_size(
                pos2(text_right - g.size().x - 12.0, r.top() + 24.0),
                g.size() + vec2(12.0, 8.0),
            );
            ui.painter()
                .rect_filled(br, theme::r(0.0, 6.0), Color32::from_black_alpha(200));
            ui.painter().galley(br.min + vec2(6.0, 4.0), g, Color32::WHITE);
        }
        if let Some(gn) = t.genre.as_deref().filter(|g| !g.trim().is_empty()) {
            let gl = ui
                .painter()
                .layout_no_wrap(format!("# {gn}"), theme::regular(12.0), Color32::WHITE);
            info_w = info_w.max(gl.size().x);
            let gr = Rect::from_min_size(
                pos2(text_right - gl.size().x - 16.0, r.top() + 56.0),
                gl.size() + vec2(16.0, 8.0),
            );
            ui.painter()
                .rect_filled(gr, 12.0, theme::film(Color32::WHITE, 40));
            ui.painter().galley(gr.min + vec2(8.0, 4.0), gl, Color32::WHITE);
            if ui
                .interact(gr, ui.id().with("tp_genre"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                acts.push(Act::Search(gn.to_owned()));
            }
        }

        // sanatçı + başlık kutuları
        let tx = pc.x + 44.0;
        let max_w = (text_right - info_w - 40.0 - tx).max(120.0);
        let ag = one_line(
            ui,
            t.artist(),
            theme::regular(15.0),
            Color32::from_gray(210),
            max_w - 14.0,
        );
        let ar = Rect::from_min_size(pos2(tx, r.top() + 22.0), ag.size() + vec2(14.0, 8.0));
        ui.painter()
            .rect_filled(ar, theme::r(0.0, 6.0), Color32::from_black_alpha(225));
        ui.painter()
            .galley(ar.min + vec2(7.0, 4.0), ag, Color32::from_gray(210));
        if ui
            .interact(ar, ui.id().with("tp_artist"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            acts.push(Act::Artist(t.clone()));
        }
        let mut size = 24.0;
        let mut g = one_line(ui, t.title(), theme::bold(size), Color32::WHITE, max_w - 14.0);
        while g.elided && size > 16.0 {
            size -= 2.0;
            g = one_line(ui, t.title(), theme::bold(size), Color32::WHITE, max_w - 14.0);
        }
        let br = Rect::from_min_size(pos2(tx, ar.bottom() + 6.0), g.size() + vec2(14.0, 10.0));
        ui.painter()
            .rect_filled(br, theme::r(0.0, 6.0), Color32::from_black_alpha(225));
        ui.painter().galley(br.min + vec2(7.0, 5.0), g, Color32::WHITE);
        if let Some(note) = self.note_of(t) {
            black_box(
                ui,
                pos2(tx, br.bottom() + 6.0),
                note.to_owned(),
                theme::regular(12.0),
                Color32::from_gray(200),
            );
        }

        // dalga formu + zamanlı yorum avatarları
        let wr = Rect::from_min_max(
            pos2(r.left() + 20.0, r.bottom() - 140.0),
            pos2(art.left() - 20.0, r.bottom() - 48.0),
        );
        if wr.width() < 80.0 {
            return;
        }
        if let Some(f) = self.waveform_widget(ui, wr, t, ui.id().with(("tp_wave", t.id))) {
            if is_cur {
                acts.push(Act::Seek(f));
            } else {
                let mut list = vec![t.clone()];
                list.extend(self.page.tracks.iter().filter(|x| x.id != t.id).cloned());
                acts.push(Act::PlayList(list, 0));
            }
        }
        self.comment_strip(ui, wr, t);
    }

    /// Dalga formunun altında zamanlı yorumların avatarları; çalan yerdeki yorum balon olarak görünür
    fn comment_strip(&mut self, ui: &mut egui::Ui, wr: Rect, t: &Track) {
        let dur = t.duration_ms().max(1) as f32;
        let timed: Vec<Comment> = self
            .page
            .comments
            .iter()
            .filter(|c| c.timestamp.is_some_and(|ts| (ts as f32) < dur))
            .take(MAX_AVATARS)
            .cloned()
            .collect();
        let y = wr.bottom() + 6.0;
        let mut hovered: Option<(Rect, Comment)> = None;
        for c in &timed {
            let x = wr.left() + c.timestamp.unwrap_or(0) as f32 / dur * wr.width();
            let ar = Rect::from_min_size(pos2(x.min(wr.right() - 18.0), y), vec2(18.0, 18.0));
            let tex = avatar_small(c).and_then(|u| self.art_tex(&u));
            widgets::art(ui, ar, tex, c.id, 0.0, false);
            let resp = ui.interact(ar, ui.id().with(("cav", c.id)), Sense::hover());
            if resp.hovered() {
                hovered = Some((ar, c.clone()));
            }
        }
        // imleç bir avatarın üstündeyse o, değilse çalan konumun son 4 sn'sindeki yorum
        let bubble = hovered.or_else(|| {
            if self.current_id() != Some(t.id) {
                return None;
            }
            let pos = self.pos_ms();
            timed
                .iter()
                .filter(|c| c.timestamp.is_some_and(|ts| ts <= pos && pos - ts < 4000))
                .max_by_key(|c| c.timestamp)
                .map(|c| {
                    let x = wr.left() + c.timestamp.unwrap_or(0) as f32 / dur * wr.width();
                    (
                        Rect::from_min_size(pos2(x.min(wr.right() - 18.0), y), vec2(18.0, 18.0)),
                        c.clone(),
                    )
                })
        });
        if let Some((ar, c)) = bubble {
            let name = c.user.as_ref().map(|u| u.username.clone()).unwrap_or_default();
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = 360.0;
            job.wrap.max_rows = 2;
            job.append(
                &name,
                0.0,
                egui::TextFormat::simple(theme::bold(12.0), theme::p().accent),
            );
            job.append(
                &format!("  {}", c.body.trim()),
                0.0,
                egui::TextFormat::simple(theme::regular(12.0), Color32::WHITE),
            );
            let g = ui.fonts(|f| f.layout_job(job));
            let w = g.size().x + 12.0;
            let x = (ar.left()).min(wr.right() - w).max(wr.left());
            let br = Rect::from_min_size(pos2(x, ar.bottom() + 4.0), g.size() + vec2(12.0, 8.0));
            ui.painter().rect_filled(br, 2.0, Color32::from_black_alpha(230));
            ui.painter().galley(br.min + vec2(6.0, 4.0), g, Color32::WHITE);
        }
    }

    /// Setin bölümleri: tıklayınca oradan çalar; uzun listede ilk birkaçı
    fn track_chapters(
        &mut self,
        ui: &mut egui::Ui,
        t: &Track,
        l: &crate::chapters::Tracklist,
        acts: &mut Vec<Act>,
    ) {
        const FIRST: usize = 8;
        let p = theme::p();
        ui.add_space(20.0);
        ui.label(
            RichText::new(tf!("{} bölüm", "{} chapters", l.items.len()))
                .font(theme::bold(15.0))
                .color(p.text),
        );
        ui.add_space(6.0);
        let key = ui.id().with(("chapters_open", t.id));
        let open = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
        let max = if open { usize::MAX } else { FIRST };
        ui.scope(|ui| self.chapter_rows(ui, t, l, max, acts));
        if l.items.len() > FIRST {
            let text = if open {
                t!("Daha az göster", "Show less")
            } else {
                t!("Hepsini göster", "Show all")
            };
            let r = ui.add(
                egui::Label::new(RichText::new(text).size(13.0).color(p.secondary)).sense(Sense::click()),
            );
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                ui.data_mut(|d| d.insert_temp(key, !open));
            }
        }
    }

    fn track_actions(&mut self, ui: &mut egui::Ui, t: &Track, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let mut x = row.left();
        let y = row.top() + 4.0;
        let liked = self.is_liked(t.id);
        if small_btn(
            ui,
            &mut x,
            y,
            if liked { Icon::Heart } else { Icon::HeartLine },
            &t.likes_count.map(fmt_count).unwrap_or_default(),
            liked,
            ui.id().with("ta_like"),
        )
        .on_hover_text(like_tip(liked))
        .clicked()
        {
            acts.push(Act::Like(t.clone()));
        }
        let has = self.in_lists.contains(&t.id);
        let add = small_btn(
            ui,
            &mut x,
            y,
            if has { Icon::Check } else { Icon::Plus },
            if has {
                t!("Listende", "Added")
            } else {
                t!("Listeme ekle", "Add to list")
            },
            has,
            ui.id().with("ta_add"),
        )
        .on_hover_text(self.quick_tip(t.id));
        if add.clicked() {
            acts.push(Act::Quick(t.clone()));
        } else if add.secondary_clicked() {
            acts.push(Act::Pick(t.clone()));
        }
        if small_btn(
            ui,
            &mut x,
            y,
            Icon::Radio,
            t!("Radyo", "Radio"),
            false,
            ui.id().with("ta_radio"),
        )
        .on_hover_text(t!(
            "Bu parçaya benzeyenlerden bitmeyen bir sıra",
            "An endless queue of tracks like this one"
        ))
        .clicked()
        {
            acts.push(Act::Radio(t.clone()));
        }
        if !t.is_file() {
            if t.is_sc()
                && small_btn(
                    ui,
                    &mut x,
                    y,
                    Icon::Repost,
                    &t.reposts_count.map(fmt_count).unwrap_or_default(),
                    false,
                    ui.id().with("ta_rep"),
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
                &mut x,
                y,
                Icon::Share,
                t!("Paylaş", "Share"),
                false,
                ui.id().with("ta_share"),
            )
            .on_hover_text(t!("Bağlantıyı kopyala", "Copy link"))
            .clicked()
            {
                acts.push(Act::Copy(t.permalink_url.clone().unwrap_or_default()));
            }
        }
        if small_btn(
            ui,
            &mut x,
            y,
            Icon::Queue,
            t!("Sıraya ekle", "Add to queue"),
            false,
            ui.id().with("ta_queue"),
        )
        .clicked()
        {
            acts.push(Act::AddQueue(t.clone()));
        }
        if t.is_sc() {
            // yorum yaz: SoundCloud'da açılır; çalıyorsa o anki saniye panoya kopyalanır
            let is_cur = self.is_current(t);
            let tip = if is_cur {
                t!(
                    "SoundCloud'da açar ve şu anki zamanı panoya kopyalar",
                    "Opens SoundCloud and copies the current time to the clipboard"
                )
            } else {
                t!("Yorumunu SoundCloud'da yaz", "Write your comment on SoundCloud")
            };
            if small_btn(
                ui,
                &mut x,
                y,
                Icon::Comment,
                t!("Yorum yaz", "Write a comment"),
                false,
                ui.id().with("ta_comment"),
            )
            .on_hover_text(tip)
            .clicked()
            {
                if is_cur {
                    ui.ctx().copy_text(fmt_time(self.pos_ms()));
                }
                acts.push(Act::Open(t.permalink_url.clone(), t!("Yorum yazmak", "comment")));
            }
        }
        let more = small_btn(ui, &mut x, y, Icon::More, "", false, ui.id().with("ta_more"));
        let popup = ui.id().with("ta_more_pop");
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        egui::popup_below_widget(ui, popup, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            self.track_menu(ui, t, None, acts)
        });
        // sağda sayılar
        let mut sx = row.right();
        for (icon, v) in [
            (Icon::Repost, t.reposts_count),
            (Icon::Heart, t.likes_count),
            (Icon::Play, t.playback_count),
        ] {
            let Some(v) = v else { continue };
            let g = ui
                .painter()
                .layout_no_wrap(fmt_count(v), theme::regular(13.0), p.secondary);
            sx -= g.size().x;
            ui.painter()
                .galley(pos2(sx, row.center().y - g.size().y / 2.0), g, p.secondary);
            sx -= 16.0;
            icons::paint(
                ui.painter(),
                icon,
                Rect::from_center_size(pos2(sx + 6.0, row.center().y), vec2(11.0, 11.0)),
                p.secondary,
            );
            sx -= 16.0;
        }
        let ly = row.bottom() + 10.0;
        ui.painter().line_segment(
            [pos2(row.left(), ly), pos2(row.right(), ly)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
        ui.add_space(10.0);
    }

    /// Sanatçı, açıklama ve yorumlar; sona yaklaşıldıysa true
    fn track_main(&mut self, ui: &mut egui::Ui, t: &Track, acts: &mut Vec<Act>) -> bool {
        let p = theme::p();
        // sanatçı satırı
        ui.horizontal_top(|ui| {
            let (av, resp) = ui.allocate_exact_size(vec2(80.0, 80.0), Sense::click());
            let url = t
                .user
                .as_ref()
                .and_then(|u| u.avatar_url.clone())
                .map(|u| u.replacen("-large.", "-t300x300.", 1));
            let tex = url.as_deref().and_then(|u| self.art_tex(u));
            widgets::art(ui, av, tex, t.id ^ 99, 0.0, true);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::Artist(t.clone()));
            }
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                if ui
                    .add(
                        egui::Label::new(RichText::new(t.artist()).font(theme::bold(16.0)).color(p.text))
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    acts.push(Act::Artist(t.clone()));
                }
                ui.add_space(8.0);
                if let Some(a) = Artist::of(t) {
                    let w = if self.is_following(a.id) { 86.0 } else { 74.0 };
                    let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
                    self.follow_button(ui, pos2(r.right(), r.center().y), a, acts);
                }
            });
        });
        if let Some(d) = t.description.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
            ui.add_space(14.0);
            ui.add(egui::Label::new(RichText::new(d).size(13.0).color(p.text)).wrap());
        }
        let text = t.description.as_deref().unwrap_or("");
        if let Some(l) = crate::chapters::parse(text, t.duration_ms()).filter(|l| l.timed) {
            self.track_chapters(ui, t, &l, acts);
        }
        ui.add_space(24.0);
        if t.is_file() {
            self.file_facts(ui, t, acts);
            return false;
        }
        if t.is_yt() {
            return false; // YouTube Music'te yorum yok
        }

        // yorumlar
        let n = t.comment_count.unwrap_or(self.page.comments.len() as u64);
        ui.horizontal(|ui| {
            icons::paint(
                ui.painter(),
                Icon::Comment,
                Rect::from_center_size(ui.cursor().min + vec2(8.0, 10.0), vec2(14.0, 14.0)),
                p.secondary,
            );
            ui.add_space(22.0);
            ui.label(
                RichText::new(tf!("{} yorum", "{} comments", fmt_count(n)))
                    .font(theme::bold(15.0))
                    .color(p.secondary),
            );
        });
        let y = ui.cursor().top() + 6.0;
        ui.painter().line_segment(
            [pos2(ui.max_rect().left(), y), pos2(ui.max_rect().right(), y)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
        ui.add_space(16.0);
        let comments = self.page.comments.clone();
        for c in &comments {
            self.comment_row(ui, c, t, acts);
        }
        if self.page.comments_busy {
            ui.vertical_centered(|ui| ui.spinner());
        } else if comments.is_empty() {
            ui.label(
                RichText::new(t!("Henüz yorum yok.", "No comments yet."))
                    .size(14.0)
                    .color(p.secondary),
            );
        }
        let (end, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
        self.page.comments_more.is_some() && ui.is_rect_visible(end.expand(400.0))
    }

    pub(super) fn comment_row(&mut self, ui: &mut egui::Ui, c: &Comment, t: &Track, acts: &mut Vec<Act>) {
        let p = theme::p();
        let tex = avatar_small(c).and_then(|u| self.art_tex(&u));
        let name = c.user.as_ref().map(|u| u.username.clone()).unwrap_or_default();
        let user_entry = c.user.as_ref().and_then(|u| {
            u.id.map(|id| crate::sc::Entry {
                kind: EntryKind::User(id),
                title: u.username.clone(),
                subtitle: String::new(),
                art_url: avatar_small(c),
                url: u.permalink_url.clone(),
            })
        });
        ui.horizontal_top(|ui| {
            let (av, aresp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
            widgets::art(ui, av, tex, c.id, 0.0, true);
            if aresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                if let Some(e) = user_entry.clone() {
                    acts.push(Act::OpenEntry(e));
                }
            }
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Label::new(RichText::new(&name).font(theme::bold(13.0)).color(p.text))
                                .sense(Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        if let Some(e) = user_entry.clone() {
                            acts.push(Act::OpenEntry(e));
                        }
                    }
                    if let Some(ts) = c.timestamp {
                        ui.label(RichText::new("·").size(12.0).color(p.secondary));
                        // zamana tıklayınca o saniyeye git
                        let at = ui
                            .add(
                                egui::Label::new(RichText::new(fmt_time(ts)).size(12.0).color(p.accent))
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(t!("Bu ana git", "Jump here"));
                        if at.clicked() {
                            let f = ts as f32 / t.duration_ms().max(1) as f32;
                            if self.is_current(t) {
                                acts.push(Act::Seek(f));
                            } else {
                                // önce çal; konuma sarma çalmaya başlayınca kullanıcıya kalır
                                acts.push(Act::PlayList(vec![t.clone()], 0));
                            }
                        }
                    }
                    if let Some(when) = c.created_at.as_deref().and_then(iso_to_unix) {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(ago_text(now_unix() - when))
                                    .size(12.0)
                                    .color(p.secondary),
                            );
                        });
                    }
                });
                ui.add(egui::Label::new(RichText::new(c.body.trim()).size(13.0).color(p.text)).wrap());
            });
        });
        ui.add_space(14.0);
    }

    fn track_side(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        ui.label(
            RichText::new(t!("BENZER PARÇALAR", "RELATED TRACKS"))
                .font(theme::bold(12.0))
                .color(p.text),
        );
        let y = ui.cursor().top() + 4.0;
        ui.painter().line_segment(
            [pos2(ui.max_rect().left(), y), pos2(ui.max_rect().right(), y)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
        ui.add_space(12.0);
        let list: Vec<Track> = self.page.tracks.iter().take(10).cloned().collect();
        for i in 0..list.len() {
            self.side_track(ui, &list, i, acts);
        }
        if self.searching {
            ui.spinner();
        } else if list.is_empty() {
            ui.label(
                RichText::new(t!("Benzer parça bulunamadı.", "No related tracks."))
                    .size(13.0)
                    .color(p.secondary),
            );
        }
    }
}
