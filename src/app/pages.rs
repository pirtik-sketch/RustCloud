//! Rust, app/pages.rs, orta alan ve ortak parçalar — sayfa yönlendirme, raflar (carousel), parça kartları,
//! dalga formlu "ses kartı", sağ sütun, bildirim balonu, görselleştirici

use super::header::CONTENT_MAX;
use super::quickadd::{drag_sense, DragSrc};
use super::widgets::{self, one_line};
use super::{App, LibTab, View};
use crate::icons::{self, Icon};
use crate::local::Artist;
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
    /// kalp: uygulama içi beğeni
    Like(Track),
    /// uygulama içi takip
    Follow(Artist),
    /// "+": hızlı listeye ekle
    Quick(Track),
    /// listeleri işaretlemeli seçici
    Pick(Track),
    /// çevrimdışı sakla / sil
    Pin(Vec<Track>),
    Unpin(u64),
    /// önerme (anahtar, görünen ad)
    Block(u64, String),
    /// bu parçadan radyo
    Radio(Track),
    /// en güzel yerini dinle
    Peek(Track),
    Import,
    RefreshHome,
    Feed,
    NewLocal(Vec<Track>),
    RemoveLocal(u64, u64),
    OpenLocal(u64),
    RenameLocal(u64),
    /// kendini yenileyen listenin kuralı; None: yenisi
    EditRule(Option<u64>),
    DeleteLocal(u64),
    ListOffline(u64),
    /// "+" düğmesinin ekleyeceği liste
    QuickTarget(u64),
    ExportLocal(u64),
    /// listeye kapak resmi seç / seçileni kaldır
    PickCover(u64),
    DropCover(u64),
    ProfTab(crate::sc::ProfileTab),
    Station,
    Url(String),
    OpenTrack(Track),
    PlayId(u64),
    /// parçayı verilen andan (ms) çal
    PlayFrom(Box<Track>, u64),
    /// şarkıya not yaz ya da notu düzenle
    Note(Track),
    /// uzun kayıtta kalınan yeri unut
    ForgetPlace(u64),
    /// bilgisayardaki dosyayı klasöründe göster
    Reveal(Track),
    /// slowed, remix, canlı… yüklemeleri
    Versions(Track),
    /// paylaşım kartı
    Share(Track),
    /// çalınamayan parçanın herkese açık yüklemeleri
    FindOther(Track),
}

impl App {
    pub(super) fn central(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(p.page))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let w = full
                    .width()
                    .min(if self.settings.tube { 1640.0 } else { CONTENT_MAX });
                let col = Rect::from_min_max(
                    pos2(full.center().x - w / 2.0, full.top()),
                    pos2(full.center().x + w / 2.0, full.bottom()),
                );
                // sağ boşluğun bir kısmı kaydırma çubuğunun: içerik üst çubukla aynı hizada biter
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(
                    pos2(col.left() + 16.0, col.top()),
                    pos2(col.right() - 16.0 + theme::SCROLL_GUTTER, col.bottom()),
                )));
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
                    View::Recap => self.recap_page(&mut inner, &mut acts),
                    View::Quiz => self.quiz_page(&mut inner, &mut acts),
                    View::Explore => self.explore_page(&mut inner, &mut acts),
                    View::Swipe => self.swipe_page(&mut inner, &mut acts),
                    View::Story => self.story_page(&mut inner, &mut acts),
                    View::Calm => self.calm_page(&mut inner, &mut acts),
                    View::Ears => self.ears_page(&mut inner, &mut acts),
                    View::Tube => self.tube_page(&mut inner, &mut acts),
                }
                if self.page.view != View::Recap {
                    self.recap.drop_card();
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
                Act::Peek(t) => self.start_peek(t, true),
                Act::AddQueue(t) => self.add_to_queue(t),
                Act::Lib(tab) => self.open_lib_tab(tab),
                Act::Search(q) => {
                    self.query = q;
                    self.submit_search();
                }
                a @ (Act::Like(_)
                | Act::Follow(_)
                | Act::Quick(_)
                | Act::Pick(_)
                | Act::Pin(_)
                | Act::Unpin(_)
                | Act::Block(..)) => self.personal_act(a),
                Act::Radio(t) => self.start_radio(t),
                Act::Import => self.open_importer(String::new()),
                Act::RefreshHome => self.refresh_home(),
                Act::Feed => self.open_feed(),
                Act::ProfTab(tab) => self.switch_profile_tab(tab),
                Act::Station => self.start_station(),
                Act::Url(u) => self.ctx.open_url(egui::OpenUrl::new_tab(u)),
                Act::OpenTrack(t) => self.open_track(t),
                Act::PlayId(id) => self.play_by_id(id),
                Act::PlayFrom(t, ms) => self.play_from(*t, ms),
                Act::ForgetPlace(id) => self.forget_place(id),
                Act::Note(t) => self.edit_note(&t),
                Act::NewLocal(tracks) => {
                    self.local_dialog = Some(super::LocalDialog::New {
                        name: String::new(),
                        tracks,
                    })
                }
                Act::RemoveLocal(id, tid) => self.remove_from_local(id, tid),
                Act::OpenLocal(id) => self.open_local(id),
                Act::RenameLocal(id) => self.rename_dialog(id),
                Act::EditRule(id) => self.open_rule(id),
                Act::DeleteLocal(id) => self.delete_local(id),
                Act::ListOffline(id) => self.toggle_list_offline(id),
                Act::QuickTarget(id) => {
                    self.settings.quick_list = Some(id);
                    self.save_settings();
                }
                Act::ExportLocal(id) => self.export_local(id),
                Act::PickCover(id) => self.pick(crate::files::Pick::Cover(id)),
                Act::DropCover(id) => self.change_cover(id, None),
                Act::Versions(t) => self.open_versions(&t),
                Act::Share(t) => self.open_share(&t),
                Act::FindOther(t) => self.find_other(&t, super::otherview::Why::Show),
                Act::Reveal(t) => {
                    if let Some(p) = crate::files::path_of(&t) {
                        crate::files::reveal(&p);
                    }
                }
            }
        }
    }

    /// Sayfanın kaydırma alanı: yeni sayfa baştan, geri gelinen sayfa kaldığı yerden başlar.
    /// Çizdikten sonra yeni yer `self.page.scroll`a yazılmalı.
    pub(super) fn page_scroll(&mut self, salt: impl std::hash::Hash) -> egui::ScrollArea {
        let sa = egui::ScrollArea::vertical().id_salt(salt).auto_shrink(false);
        match self.scroll_to.take() {
            Some(y) => sa.vertical_scroll_offset(y),
            None => sa,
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
            // aynı parça iki rafın aynı sırasında olabilir: kimlikler rafa özel olsun
            ui.push_id(sid, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::r(22.0, 18.0);
                    for i in 0..n {
                        let (r, _) = ui.allocate_exact_size(card, Sense::hover());
                        if ui.is_rect_visible(r) {
                            draw(self, ui, r, i);
                        }
                    }
                });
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
            ui.painter().circle_filled(
                c,
                17.0,
                if resp.hovered() {
                    theme::mix(p.popup, p.text, 0.18)
                } else {
                    p.popup
                },
            );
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

    /// Kare parça kartı: kapak + üstüne gelince oynat ve "+", başlık, sanatçı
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
        let rad = widgets::art_radius(art, 2.0);
        let resp = ui.interact(art, ui.id().with(("card", t.id, i)), drag_sense(ui));
        self.drag_source(&resp, t, DragSrc::Other);
        // üstündeki küçük düğmelere geçince kapak "bırakılmış" sayılmasın
        let hov = ui.rect_contains_pointer(art) && self.drag.is_none();
        if hov && !p.classic {
            widgets::shadow(ui.painter(), art, rad, 22.0, 110);
        }
        let tex = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 2.0, false);
        self.place_line(ui.painter(), art, t);
        let is_cur = self.is_current(t);
        if hov || is_cur {
            ui.painter()
                .rect_filled(art, rad, Color32::from_black_alpha(if hov { 90 } else { 40 }));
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
                p.on_accent,
            );
        }
        let tt = t.clone();
        resp.context_menu(|ui| self.track_menu(ui, &tt, None, acts));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::PlayList(list.to_vec(), i));
        }
        // köşede "+" ve kalp
        if hov || self.in_lists.contains(&t.id) {
            let br = Rect::from_center_size(art.right_bottom() - vec2(22.0, 22.0), vec2(30.0, 30.0));
            self.add_button(ui, br, t, ui.id().with(("card_add", t.id, i)), true);
        }
        let liked = self.is_liked(t.id);
        if hov || liked {
            let hr = Rect::from_center_size(art.left_bottom() + vec2(22.0, -22.0), vec2(30.0, 30.0));
            let h = ui
                .interact(hr, ui.id().with(("card_like", t.id, i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter()
                .circle_filled(hr.center(), 15.0, Color32::from_black_alpha(190));
            icons::paint(
                ui.painter(),
                if liked { Icon::Heart } else { Icon::HeartLine },
                Rect::from_center_size(hr.center(), vec2(14.0, 14.0)),
                if liked || h.hovered() {
                    p.accent
                } else {
                    Color32::WHITE
                },
            );
            if h.on_hover_text(like_tip(liked)).clicked() {
                acts.push(Act::Like(t.clone()));
            }
        }
        let tc = if is_cur {
            p.accent
        } else if self.can_play(t) {
            p.text
        } else {
            p.faint
        };
        let mut tx = r.left();
        if t.is_explicit() {
            tx += widgets::explicit_badge(ui.painter(), pos2(tx, art.bottom() + 17.0));
        }
        let at = pos2(tx, art.bottom() + 8.0);
        let over = ui.rect_contains_pointer(r);
        let title_rect = widgets::sliding(ui, at, t.title(), theme::bold(14.0), tc, r.right() - tx, over);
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
        if resp.hovered() && !p.classic {
            let rad = if round { art.width() / 2.0 } else { 10.0 };
            widgets::shadow(ui.painter(), art, rad, 22.0, 110);
        }
        widgets::art(ui, art, tex, super::entry_id(e), 2.0, round);
        if resp.hovered() && !round {
            ui.painter()
                .rect_filled(art, widgets::art_radius(art, 2.0), Color32::from_black_alpha(70));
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
        let is_cur = self.is_current(t);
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
        let idle = wave_idle();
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
        let aresp = ui.interact(art, ui.id().with(("sc_art", t.id, i)), drag_sense(ui));
        self.drag_source(&aresp, &t, DragSrc::Other);
        aresp.context_menu(|ui| self.track_menu(ui, &t, None, acts));
        if aresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::PlayList(list.to_vec(), i));
        }
        let x = art.right() + 16.0;
        let is_cur = self.is_current(&t);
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
            p.on_accent,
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
        } else if self.can_play(&t) {
            p.text
        } else {
            p.faint
        };
        let mut title = t.title().to_owned();
        if let Some(note) = self.note_of(&t) {
            title = format!("{title}  ·  {note}");
        }
        let mut tx = x + 52.0;
        if t.is_explicit() {
            tx += widgets::explicit_badge(ui.painter(), pos2(tx, top + 30.0));
        }
        let (at, w) = (pos2(tx, top + 20.0), tw - (tx - x - 52.0));
        let over = ui.rect_contains_pointer(Rect::from_min_size(at, vec2(w, 22.0)));
        let title_rect = widgets::sliding(ui, at, &title, theme::bold(15.0), tc, w, over);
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
        let liked = self.is_liked(t.id);
        let likes = t.likes_count.map(fmt_count).unwrap_or_default();
        let bid = |k: &str| ui.id().with((k, t.id, i));
        let (b_like, b_add, b_rep, b_share, b_queue, b_more) = (
            bid("b_like"),
            bid("b_add"),
            bid("b_rep"),
            bid("b_share"),
            bid("b_queue"),
            bid("b_more"),
        );
        let heart = if liked { Icon::Heart } else { Icon::HeartLine };
        if small_btn(ui, &mut bx, by, heart, &likes, liked, b_like)
            .on_hover_text(like_tip(liked))
            .clicked()
        {
            acts.push(Act::Like(t.clone()));
        }
        let has = self.in_lists.contains(&t.id);
        let (icon, label) = if has {
            (Icon::Check, t!("Listende", "Added"))
        } else {
            (Icon::Plus, t!("Listeme ekle", "Add to list"))
        };
        let add = small_btn(ui, &mut bx, by, icon, label, has, b_add).on_hover_text(self.quick_tip(t.id));
        if add.clicked() {
            acts.push(Act::Quick(t.clone()));
        } else if add.secondary_clicked() {
            acts.push(Act::Pick(t.clone()));
        }
        if small_btn(ui, &mut bx, by, Icon::Queue, "", false, b_queue)
            .on_hover_text(t!("Sıraya ekle", "Add to queue"))
            .clicked()
        {
            acts.push(Act::AddQueue(t.clone()));
        }
        if !t.is_file() {
            let reposts = t.reposts_count.map(fmt_count).unwrap_or_default();
            if t.is_sc()
                && small_btn(ui, &mut bx, by, Icon::Repost, &reposts, false, b_rep)
                    .on_hover_text(t!("SoundCloud'da yeniden paylaş", "Repost on SoundCloud"))
                    .clicked()
            {
                acts.push(Act::Open(
                    t.permalink_url.clone(),
                    t!("Yeniden paylaşmak", "repost it"),
                ));
            }
            if small_btn(ui, &mut bx, by, Icon::Share, "", false, b_share)
                .on_hover_text(t!("Bağlantıyı kopyala", "Copy link"))
                .clicked()
            {
                acts.push(Act::Copy(t.permalink_url.clone().unwrap_or_default()));
            }
        }
        let more = small_btn(ui, &mut bx, by, Icon::More, "", false, b_more);
        let popup = ui.id().with(("more_pop", t.id, i));
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        egui::popup_below_widget(ui, popup, &more, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            self.track_menu(ui, &t, None, acts)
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

    /// Uygulamadaki ve (varsa) hesaptaki beğenilerin başı, tekrarsız
    pub(super) fn likes_head(&self, n: usize) -> Vec<Track> {
        self.likes
            .iter()
            .chain(
                self.likes_preview
                    .iter()
                    .filter(|t| !self.like_ids.contains(&t.id)),
            )
            .take(n)
            .cloned()
            .collect()
    }

    /// Ana sayfa ve akıştaki sağ sütun: beğeniler, takip edilenler, geçmiş. Hesap gerekmez.
    pub(super) fn right_column(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let all = t!("Tümünü gör", "View all");
        let likes = self.likes_head(3);
        if !likes.is_empty() {
            let n = self.likes.len()
                + self
                    .liked
                    .iter()
                    .filter(|id| !self.like_ids.contains(id))
                    .count()
                    .max(
                        self.likes_preview
                            .iter()
                            .filter(|t| !self.like_ids.contains(&t.id))
                            .count(),
                    );
            if side_head(ui, &tf!("{} BEĞENİ", "{} LIKES", fmt_count(n as u64)), Some(all)) {
                acts.push(Act::Lib(LibTab::Likes));
            }
            for i in 0..likes.len() {
                self.side_track(ui, &likes, i, acts);
            }
            ui.add_space(18.0);
        }
        let artists: Vec<Entry> = self
            .follows
            .iter()
            .map(super::personal::artist_entry)
            .chain(
                self.lib_artists
                    .iter()
                    .filter(|e| !self.follow_ids.contains(&super::entry_id(e)))
                    .cloned(),
            )
            .take(3)
            .collect();
        if !artists.is_empty() {
            if side_head(ui, t!("TAKİP ETTİKLERİN", "FOLLOWING"), Some(all)) {
                acts.push(Act::Lib(LibTab::Following));
            }
            for e in &artists {
                self.side_entry(ui, e, acts);
            }
            ui.add_space(18.0);
        }
        if !self.history.is_empty() {
            if side_head(ui, t!("DİNLEME GEÇMİŞİ", "LISTENING HISTORY"), Some(all)) {
                acts.push(Act::Lib(LibTab::History));
            }
            let hist: Vec<Track> = self.history.iter().take(4).cloned().collect();
            for i in 0..hist.len() {
                // aynı parça beğenilerin aynı sırasında da olabilir
                ui.push_id("hist", |ui| self.side_track(ui, &hist, i, acts));
            }
            ui.add_space(18.0);
        }
        // henüz hiçbir şey yokken: hesapsız neler yapılabildiği
        if likes.is_empty() && artists.is_empty() {
            Frame::none()
                .fill(p.card)
                .rounding(theme::r(4.0, 12.0))
                .inner_margin(Margin::same(16.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(t!("Hesap açman gerekmiyor", "No account needed"))
                            .font(theme::bold(15.0))
                            .color(p.text),
                    );
                    ui.add_space(6.0);
                    for (icon, text) in [
                        (
                            Icon::Plus,
                            t!(
                                "“+” parçayı tek tıkla listene ekler",
                                "“+” adds a track to your list in one click"
                            ),
                        ),
                        (
                            Icon::Heart,
                            t!(
                                "Kalp, beğenilerini bu bilgisayarda tutar",
                                "The heart keeps your likes on this computer"
                            ),
                        ),
                        (
                            Icon::Person,
                            t!(
                                "Takip ettiklerinin yeni parçaları Akış'a düşer",
                                "New tracks by artists you follow land in your Feed"
                            ),
                        ),
                    ] {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
                        icons::paint(
                            ui.painter(),
                            icon,
                            Rect::from_center_size(pos2(r.left() + 9.0, r.center().y), vec2(12.0, 12.0)),
                            p.accent,
                        );
                        let g = ui.painter().layout(
                            text.to_owned(),
                            theme::regular(12.5),
                            p.secondary,
                            r.width() - 30.0,
                        );
                        ui.painter().galley(
                            pos2(r.left() + 28.0, r.center().y - g.size().y / 2.0),
                            g,
                            p.secondary,
                        );
                    }
                });
        }
    }

    pub(super) fn side_track(&mut self, ui: &mut egui::Ui, list: &[Track], i: usize, acts: &mut Vec<Act>) {
        let p = theme::p();
        let t = &list[i];
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), drag_sense(ui));
        self.drag_source(&resp, t, DragSrc::Other);
        let hov = ui.rect_contains_pointer(r) && self.drag.is_none();
        if hov && !p.classic {
            ui.painter()
                .rect_filled(r.expand2(vec2(8.0, 0.0)).translate(vec2(0.0, -2.0)), 10.0, p.card);
        }
        let art = Rect::from_min_size(pos2(r.left(), r.top() + 4.0), vec2(50.0, 50.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 0.0, false);
        if hov {
            ui.painter().circle_filled(art.center(), 14.0, p.accent);
            icons::paint(
                ui.painter(),
                Icon::Play,
                Rect::from_center_size(art.center() + vec2(1.5, 0.0), vec2(9.0, 11.0)),
                p.on_accent,
            );
        }
        let x = art.right() + 12.0;
        let has = self.in_lists.contains(&t.id);
        let w = r.right() - x - if hov || has { 32.0 } else { 0.0 };
        ui.painter().galley(
            pos2(x, r.top() + 4.0),
            one_line(ui, t.artist(), theme::regular(12.0), p.secondary, w),
            p.secondary,
        );
        let tc = if self.is_current(t) { p.accent } else { p.text };
        let at = pos2(x, r.top() + 20.0);
        widgets::sliding(ui, at, t.title(), theme::bold(13.0), tc, w, hov);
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
        resp.context_menu(|ui| self.track_menu(ui, t, None, acts));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::PlayList(list.to_vec(), i));
        }
        if hov || has {
            let br = Rect::from_center_size(pos2(r.right() - 13.0, r.top() + 29.0), vec2(26.0, 26.0));
            self.add_button(ui, br, t, resp_id(ui, "side_add", t.id, i), false);
        }
    }

    pub(super) fn side_entry(&mut self, ui: &mut egui::Ui, e: &Entry, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
        let av = Rect::from_min_size(pos2(r.left(), r.top() + 6.0), vec2(48.0, 48.0));
        let tex = e.art_url.as_deref().and_then(|u| self.art_tex(u));
        widgets::art(ui, av, tex, super::entry_id(e), 0.0, true);
        let x = av.right() + 12.0;
        let w = r.right() - x - 100.0;
        let ty = if e.subtitle.is_empty() { 21.0 } else { 12.0 };
        ui.painter().galley(
            pos2(x, r.top() + ty),
            one_line(ui, &e.title, theme::bold(14.0), p.text, w),
            p.text,
        );
        ui.painter().galley(
            pos2(x, r.top() + 32.0),
            one_line(ui, &e.subtitle, theme::regular(12.0), p.secondary, w),
            p.secondary,
        );
        if let EntryKind::User(uid) = e.kind {
            let a = artist_of(e, uid);
            if self.follow_button(ui, pos2(r.right(), r.center().y), a, acts) {
                return;
            }
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::OpenEntry(e.clone()));
        }
    }

    /// SoundCloud tarzı "Takip et / Takiptesin" düğmesi; sağ kenarı `right_mid`. Tıklandıysa true.
    /// Takip uygulamada tutulur, hesap gerekmez.
    pub(super) fn follow_button(
        &mut self,
        ui: &mut egui::Ui,
        right_mid: egui::Pos2,
        a: Artist,
        acts: &mut Vec<Act>,
    ) -> bool {
        let p = theme::p();
        let uid = a.id;
        let follows = self.is_following(uid);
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
        let rad = theme::r(3.0, br.height() / 2.0);
        if follows {
            ui.painter()
                .rect_stroke(br, rad, egui::Stroke::new(1.0_f32, p.accent));
        } else {
            ui.painter()
                .rect_filled(br, rad, if b.hovered() { p.secondary } else { p.text });
        }
        ui.painter().galley(br.center() - g.size() / 2.0, g, fg);
        if b.clicked() {
            acts.push(Act::Follow(a));
            return true;
        }
        false
    }

    /// Sağ altta kısa süreli bildirim; "Geri al" gibi düğmeleri olabilir
    pub(super) fn toast(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let Some(n) = &self.notice else { return };
        let mut run = None;
        let mut close = false;
        // sağ altta panel açıksa onun üstüne binmesin
        let (side, dx) = if self.sound.is_some() || self.queue_open {
            (Align2::LEFT_BOTTOM, 20.0)
        } else {
            (Align2::RIGHT_BOTTOM, -20.0)
        };
        egui::Area::new(egui::Id::new("toast"))
            .anchor(side, vec2(dx, -super::playerbar::bar_h() - 16.0))
            .order(egui::Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                widgets::popup_frame()
                    .fill(if p.dark {
                        p.popup
                    } else {
                        Color32::from_rgb(44, 44, 48)
                    })
                    .inner_margin(Margin::symmetric(16.0, 11.0))
                    .show(ui, |ui| {
                        ui.set_max_width(440.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 14.0;
                            let c = if n.is_err {
                                Color32::from_rgb(255, 140, 120)
                            } else {
                                Color32::WHITE
                            };
                            let l = egui::Label::new(RichText::new(&n.msg).size(13.0).color(c))
                                .sense(Sense::click());
                            close = ui.add(l).clicked();
                            for (label, act) in &n.actions {
                                let b = egui::Label::new(
                                    RichText::new(*label).font(theme::bold(13.0)).color(p.accent),
                                )
                                .sense(Sense::click());
                                if ui
                                    .add(b)
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    run = Some(act.clone());
                                }
                            }
                        });
                    });
            });
        if let Some(a) = run {
            self.run_notice_act(a);
        } else if close {
            self.notice = None;
        }
    }

    // ---------- görselleştirici ----------

    pub(super) fn visualizer_page(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let r = ui.available_rect_before_wrap();
        ui.allocate_rect(r, Sense::hover());
        let bg = Rect::from_min_max(pos2(r.left() - 16.0, r.top()), pos2(r.right() + 16.0, r.bottom()));
        if p.classic || !self.backdrop.visible() {
            widgets::vgradient(
                ui.painter(),
                bg,
                theme::darken(p.accent, if p.dark { 0.25 } else { 0.9 }),
                p.bg,
            );
        }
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
    ui.painter()
        .rect_filled(br, theme::r(0.0, 6.0), Color32::from_black_alpha(225));
    ui.painter().galley(br.min + vec2(7.0, 4.0), g, color);
    br
}

/// Kalp düğmesinin ipucu
pub(super) fn like_tip(liked: bool) -> &'static str {
    if liked {
        t!("Beğendin · kaldırmak için tıkla", "Liked · click to remove")
    } else {
        t!("Beğen (hesap gerekmez)", "Like (no account needed)")
    }
}

/// Dalga formunun çalınmamış kısmı
pub(super) fn wave_idle() -> Color32 {
    let p = theme::p();
    match (p.dark, p.classic) {
        (true, true) => Color32::from_gray(110),
        (true, false) => theme::film(Color32::WHITE, 92),
        (false, true) => Color32::from_gray(150),
        (false, false) => Color32::from_black_alpha(84),
    }
}

/// Listedeki kişi satırından takip kaydı
pub(super) fn artist_of(e: &Entry, uid: u64) -> Artist {
    Artist {
        id: uid,
        name: e.title.clone(),
        avatar: e.art_url.clone(),
        url: e.url.clone(),
    }
}

fn resp_id(ui: &egui::Ui, kind: &'static str, id: u64, i: usize) -> egui::Id {
    ui.id().with((kind, id, i))
}

/// Kartların altındaki küçük düğme (ikon + yazı)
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
    let w = 28.0 + if label.is_empty() { 0.0 } else { g.size().x + 8.0 };
    let r = Rect::from_min_size(pos2(*x, y), vec2(w, 26.0));
    *x += w + 8.0;
    let resp = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if p.classic {
        ui.painter().rect_stroke(
            r,
            3.0,
            egui::Stroke::new(1.0_f32, if resp.hovered() { p.secondary } else { p.outline }),
        );
    } else {
        ui.painter()
            .rect_filled(r, 13.0, if resp.hovered() { p.surface_hi } else { p.surface });
    }
    let c = if active { p.accent } else { p.text };
    icons::paint(
        ui.painter(),
        icon,
        Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(12.0, 12.0)),
        c,
    );
    if !label.is_empty() {
        let at = pos2(r.left() + 26.0, r.center().y - g.size().y / 2.0);
        ui.painter().galley_with_override_text_color(at, g, c);
    }
    resp
}

pub(super) fn side_head(ui: &mut egui::Ui, title: &str, link: Option<&str>) -> bool {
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

impl App {
    /// Parça menüsü (sağ tık ve "…"). `in_local`: satır bir yerel listedeyse o listenin kimliği
    pub(super) fn track_menu(
        &self,
        ui: &mut egui::Ui,
        t: &Track,
        in_local: Option<u64>,
        acts: &mut Vec<Act>,
    ) {
        ui.set_min_width(230.0);
        let mut item = |ui: &mut egui::Ui, text: &str, act: Act| {
            if ui.button(text).clicked() {
                acts.push(act);
                ui.close_menu();
            }
        };
        item(
            ui,
            t!("Sıradaki olarak çal", "Play next"),
            Act::PlayNext(t.clone()),
        );
        item(ui, t!("Sıraya ekle", "Add to queue"), Act::AddQueue(t.clone()));
        item(
            ui,
            t!("Bu parçadan radyo başlat", "Start radio from this track"),
            Act::Radio(t.clone()),
        );
        if t.is_playable() {
            item(
                ui,
                t!("En güzel yerini dinle", "Hear the best part"),
                Act::Peek(t.clone()),
            );
        }
        if !t.is_file() {
            item(
                ui,
                t!(
                    "Diğer hâlleri (slowed, remix…)",
                    "Other versions (slowed, remix…)"
                ),
                Act::Versions(t.clone()),
            );
        }
        if crate::other::needed(t) {
            item(
                ui,
                t!("Başka yüklemesini bul", "Find another upload"),
                Act::FindOther(t.clone()),
            );
        }
        ui.separator();
        let liked = self.is_liked(t.id);
        item(
            ui,
            if liked {
                t!("Beğeniyi kaldır", "Remove like")
            } else {
                t!("Beğen", "Like")
            },
            Act::Like(t.clone()),
        );
        if !self.in_lists.contains(&t.id) {
            let name = self
                .quick_target()
                .and_then(|q| self.locals.iter().find(|l| l.id == q))
                .map_or(t!("Favorilerim", "My favourites"), |l| l.name.as_str());
            item(
                ui,
                &tf!("“{}” listesine ekle", "Add to “{}”", name),
                Act::Quick(t.clone()),
            );
        }
        item(
            ui,
            t!(
                "Listelerim… (Ctrl+D: hızlı ekle)",
                "My playlists… (Ctrl+D: quick add)"
            ),
            Act::Pick(t.clone()),
        );
        if let Some(lid) = in_local {
            item(
                ui,
                t!("Bu listeden çıkar", "Remove from this playlist"),
                Act::RemoveLocal(lid, t.id),
            );
        }
        let text = match self.note_for(t.id) {
            Some(_) => t!("Notu düzenle…", "Edit the note…"),
            None => t!("Not yaz…", "Write a note…"),
        };
        item(ui, text, Act::Note(t.clone()));
        if self.place_frac(t).is_some() {
            item(
                ui,
                t!("Kaldığım yeri unut", "Forget where I left off"),
                Act::ForgetPlace(t.id),
            );
        }
        if self.is_offline(t.id) {
            item(
                ui,
                t!("Çevrimdışı kopyayı sil", "Remove offline copy"),
                Act::Unpin(t.id),
            );
        } else if t.is_playable() && !t.is_preview() && !t.is_file() {
            item(
                ui,
                t!("Çevrimdışı sakla", "Save for offline"),
                Act::Pin(vec![t.clone()]),
            );
        }
        ui.separator();
        item(
            ui,
            if t.is_yt() {
                t!("Parça sayfası", "Track page")
            } else {
                t!("Parça sayfası ve yorumlar", "Track page and comments")
            },
            Act::OpenTrack(t.clone()),
        );
        item(ui, t!("Sanatçıya git", "Go to artist"), Act::Artist(t.clone()));
        if let Some(a) = Artist::of(t) {
            item(
                ui,
                if self.is_following(a.id) {
                    t!("Sanatçıyı takipten çık", "Unfollow artist")
                } else {
                    t!("Sanatçıyı takip et", "Follow artist")
                },
                Act::Follow(a),
            );
        }
        ui.menu_button(t!("Bunu önerme", "Don't recommend"), |ui| {
            let mut pick = |ui: &mut egui::Ui, text: &str, key: u64, name: &str| {
                if ui.button(text).clicked() {
                    acts.push(Act::Block(key, name.to_owned()));
                    ui.close_menu();
                }
            };
            pick(ui, t!("Bu parçayı", "This track"), t.id, t.title());
            if let Some(a) = t.artist_id() {
                pick(
                    ui,
                    t!("Bu sanatçıyı", "This artist"),
                    super::personal::artist_key(a),
                    t.artist(),
                );
            }
        });
        ui.menu_button(t!("Kopyala", "Copy"), |ui| {
            let mut copy = |ui: &mut egui::Ui, text: &str, v: String| {
                if ui.button(text).clicked() {
                    acts.push(Act::Copy(v));
                    ui.close_menu();
                }
            };
            if let Some(u) = &t.permalink_url {
                copy(ui, t!("Şarkı bağlantısı", "Song link"), u.clone());
            }
            copy(
                ui,
                t!("Sanatçı — Şarkı", "Artist — Song"),
                format!("{} — {}", t.artist(), t.title()),
            );
            copy(ui, t!("Şarkı adı", "Song title"), t.title().to_owned());
        });
        let text = t!("Paylaşım kartı yap…", "Make a share card…");
        if ui.button(text).clicked() {
            acts.push(Act::Share(t.clone()));
            ui.close_menu();
        }
        ui.separator();
        if t.is_file() {
            if ui.button(t!("Dosyanın yerini aç", "Show in folder")).clicked() {
                acts.push(Act::Reveal(t.clone()));
                ui.close_menu();
            }
            return;
        }
        if let Some(u) = t.permalink_url.clone().filter(|_| t.is_yt()) {
            if ui
                .button(t!("YouTube Music'te aç", "Open on YouTube Music"))
                .clicked()
            {
                acts.push(Act::Url(u));
                ui.close_menu();
            }
            return;
        }
        let web = if t.is_downloadable() {
            t!(
                "SoundCloud'da aç (sanatçı indirmeye açmış)",
                "Open on SoundCloud (free download)"
            )
        } else {
            t!("SoundCloud'da aç", "Open on SoundCloud")
        };
        if ui.button(web).clicked() {
            acts.push(Act::Open(t.permalink_url.clone(), t!("Parça", "view it")));
            ui.close_menu();
        }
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
