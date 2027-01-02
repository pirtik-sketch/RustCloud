//! Rust, app/now.rs, "Şimdi çalıyor" ekranı — kapağın renklerinden canlı arka plan, solda büyük kapak (ya da dönen plak)
//! ve eylemler, sağda sözler / sıradaki / benzer parçalar / yorumlar. Öteki görünümler looks.rs'te; F11 tam ekran.

use super::looks::Turntable;
use super::pages::{like_tip, small_btn, Act};
use super::playerbar::bar_h;
use super::widgets::{self, one_line};
use super::{App, Msg};
use crate::icons::{self, Icon};
use crate::sc::{Comment, Track};
use crate::settings::NowLook;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Color32, Frame, Layout, Rect, RichText, Sense};
use std::time::Instant;

/// Pencere bundan genişse kapağın yanına sözler, sıra… sığar
pub(super) const TWO_COLUMNS: f32 = 860.0;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum NowTab {
    #[default]
    Lyrics,
    Queue,
    Related,
    Comments,
    /// slowed, remix, canlı…
    Versions,
    /// setin bölümleri
    Set,
}

/// Parçaya bağlı, istendikçe yüklenen liste
pub(super) enum Lazy<T> {
    Loading,
    Ready(Vec<T>),
    Failed(String),
}

#[derive(Default)]
pub(super) struct Now {
    pub open: bool,
    pub tab: NowTab,
    /// yalnızca kapak
    pub cover_only: bool,
    pub fullscreen: bool,
    pub look: NowLook,
    /// fare en son ne zaman kıpırdadı (düğmeler ona göre kaybolur)
    pub moved: Option<Instant>,
    pub disc: Turntable,
    /// geri tuşuyla kapandı: ileri tuşu yeniden açar
    pub reopen: bool,
    pub related: Option<(u64, Lazy<Track>)>,
    pub comments: Option<(u64, Lazy<Comment>)>,
}

impl App {
    pub(super) fn open_now(&mut self, tab: NowTab) {
        self.show_now();
        self.now.tab = tab;
        self.now.cover_only = false;
        // istenen sekme seçili görünümde yoksa bu seferlik görünen birine geç
        self.now.look = match (self.now.look, tab) {
            (NowLook::Poster, NowTab::Lyrics) => NowLook::Lyrics,
            (NowLook::Poster | NowLook::Lyrics, t) if t != NowTab::Lyrics => NowLook::Cover,
            (l, _) => l,
        };
        if tab == NowTab::Queue {
            self.queue_open = false;
        }
    }

    /// Ekranı seçili görünümüyle aç
    pub(super) fn show_now(&mut self) {
        if !self.now.open {
            self.now.look = self.settings.now_look;
            self.now.moved = None;
            self.now.disc = Turntable::default();
        }
        self.now.open = true;
    }

    pub(super) fn close_now(&mut self) {
        self.close_karaoke();
        self.drop_record();
        self.now.open = false;
        self.set_fullscreen(false);
    }

    pub(super) fn toggle_now(&mut self) {
        if self.now.open {
            self.close_now();
        } else {
            self.show_now();
        }
    }

    pub(super) fn set_fullscreen(&mut self, on: bool) {
        if on != self.now.fullscreen {
            self.now.fullscreen = on;
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        }
    }

    /// Açık sekmenin verisini parça değiştikçe iste
    fn now_fetch(&mut self) {
        let Some(id) = self.current_id() else { return };
        match self.now.tab {
            NowTab::Lyrics => self.ensure_lyrics(),
            NowTab::Queue | NowTab::Set | NowTab::Versions => {}
            NowTab::Related => {
                if self.now.related.as_ref().map(|r| r.0) != Some(id) {
                    self.now.related = Some((id, Lazy::Loading));
                    let sc = self.sc.clone();
                    self.spawn(move || Msg::NowRelated {
                        id,
                        res: sc.related(id),
                    });
                }
            }
            NowTab::Comments => {
                if self.now.comments.as_ref().map(|r| r.0) != Some(id) {
                    self.now.comments = Some((id, Lazy::Loading));
                    let sc = self.sc.clone();
                    self.spawn(move || Msg::NowComments {
                        id,
                        res: sc.comments(id),
                    });
                }
            }
        }
    }

    /// `a`: düğmelerin görünürlüğü (bkz. looks.rs)
    pub(super) fn now_view(&mut self, ctx: &egui::Context, a: f32) {
        let p = theme::p();
        let look = self.now.look;
        self.now_fetch();
        let mut acts = Vec::new();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                // alt çubuk kaybolunca içerik yerinden oynamasın
                let screen = ctx.screen_rect();
                let full = screen.with_max_y(screen.bottom() - bar_h());
                // altta müzikle oynayan hafif çubuklar
                let low = screen.bottom() - bar_h() * a;
                if self.is_playing() && look != NowLook::Poster {
                    let bands = self.viz_bands.clone();
                    widgets::draw_spectrum(
                        ui.painter(),
                        Rect::from_min_max(pos2(full.left(), low - 90.0), pos2(full.right(), low)),
                        &bands,
                        theme::fade(p.text, 0.07),
                        6.0,
                    );
                }
                if a > 0.01 {
                    self.now_top(ui, full, a);
                }
                let body = Rect::from_min_max(full.min + vec2(0.0, 48.0), full.max);
                let Some(t) = self.current().cloned() else {
                    self.now_empty(ui, body);
                    return;
                };
                match look {
                    NowLook::Poster => return self.poster_text(ui, body, &t, a),
                    NowLook::Lyrics => return self.lyrics_look(ui, body, &t, a),
                    _ => {}
                }
                let two = body.width() > TWO_COLUMNS && !self.now.cover_only;
                let left = if two {
                    Rect::from_min_size(body.min, vec2(body.width() * 0.43, body.height()))
                } else {
                    body
                };
                // dar pencerede yan panel açıkken kapak yerine panel gösterilir
                let side_only = !two && !self.now.cover_only;
                if !side_only {
                    self.now_cover(ui, left, &t, &mut acts);
                }
                if two || side_only {
                    let right = if two {
                        Rect::from_min_max(pos2(left.right() + 10.0, body.top()), body.max - vec2(40.0, 0.0))
                    } else {
                        body.shrink2(vec2(28.0, 0.0))
                    };
                    self.now_side(ui, right, &t, &mut acts);
                }
            });
        self.apply_acts(acts);
    }

    fn now_top(&mut self, ui: &mut egui::Ui, full: Rect, a: f32) {
        let p = theme::p();
        let sides = matches!(self.now.look, NowLook::Cover | NowLook::Record);
        let bar = Rect::from_min_size(full.min + vec2(18.0, 8.0), vec2(full.width() - 36.0, 36.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let ui = &mut child;
        ui.multiply_opacity(a);
        if icons::button(ui, Icon::Chevron, 32.0, false)
            .on_hover_text(t!("Kapat (Esc)", "Close (Esc)"))
            .clicked()
        {
            self.toggle_now();
        }
        ui.label(
            RichText::new(t!("Şimdi çalıyor", "Now playing"))
                .font(theme::bold(14.0))
                .color(p.secondary),
        );
        // nereden: görünüm seçiciye kadar yer varsa
        let room = bar.center().x - 190.0 - ui.cursor().left();
        if let Some((name, opens)) = self.origin_label().filter(|_| room > 90.0) {
            let g = one_line(ui, &format!("·  {name}"), theme::regular(14.0), p.secondary, room);
            let (r, resp) = ui.allocate_exact_size(g.size(), Sense::click());
            let c = if opens && resp.hovered() {
                p.accent
            } else {
                p.secondary
            };
            ui.painter().galley_with_override_text_color(r.min, g, c);
            if opens
                && resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t!("Çaldığı yere git", "Go to where it's playing from"))
                    .clicked()
            {
                self.open_origin();
            }
        }
        if bar.width() > 640.0 {
            self.look_switch(ui, bar.center());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icons::button(ui, Icon::Fullscreen, 32.0, self.now.fullscreen)
                .on_hover_text(t!("Tam ekran (F11)", "Full screen (F11)"))
                .clicked()
            {
                let on = !self.now.fullscreen;
                self.set_fullscreen(on);
            }
            if icons::button(ui, Icon::Mic, 32.0, false)
                .on_hover_text(t!(
                    "Karaoke: bütün ekranda sözler, vokal kısık",
                    "Karaoke: full-screen lyrics with the vocals turned down"
                ))
                .clicked()
            {
                self.open_karaoke();
            }
            if sides
                && icons::button(ui, Icon::Expand, 32.0, self.now.cover_only)
                    .on_hover_text(t!("Yan bilgileri gizle", "Hide the side panel"))
                    .clicked()
            {
                self.now.cover_only = !self.now.cover_only;
            }
        });
    }

    /// Büyük kapak, başlık, sanatçı ve eylemler
    fn now_cover(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track, acts: &mut Vec<Act>) {
        let p = theme::p();
        let text_h = 128.0;
        let side = (r.width() - 96.0)
            .min(r.height() - text_h - 40.0)
            .clamp(120.0, 560.0);
        let top = r.center().y - (side + text_h) / 2.0;
        // çalarken kapak hafifçe büyür
        let k = ui
            .ctx()
            .animate_bool(egui::Id::new("now_cover_k"), self.is_playing());
        let grown = 0.955 + 0.045 * k;
        let mid = pos2(r.center().x, top + side / 2.0);
        let left = if self.now.look == NowLook::Record {
            let whole = Rect::from_center_size(mid, vec2(side, side));
            self.record_view(ui, whole, t);
            whole.left()
        } else {
            let art = Rect::from_center_size(mid, vec2(side, side) * grown);
            widgets::shadow(ui.painter(), art, 16.0, 60.0, 150);
            let small = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
            let big = t.art_url("t500x500").and_then(|u| self.art_tex(&u));
            match big.or(small) {
                Some(tex) => egui::Image::new((tex, art.size()))
                    .rounding(16.0)
                    .paint_at(ui, art),
                None => widgets::art(ui, art, None, t.id, 16.0, false),
            }
            art.left()
        };
        let held = self.now.look == NowLook::Record && self.record_held();
        if !held {
            self.note_sticker(ui, Rect::from_center_size(mid, vec2(side, side) * grown), t);
        }
        let mut y = top + side + 18.0;
        let mut tx = left;
        if t.is_explicit() {
            tx += widgets::explicit_badge(ui.painter(), pos2(tx, y + 14.0));
        }
        let names = Rect::from_min_size(pos2(left, y), vec2(side, 54.0));
        let hov = ui.rect_contains_pointer(names);
        let w = side - (tx - left);
        let tr = widgets::sliding(ui, pos2(tx, y), t.title(), theme::bold(23.0), p.text, w, hov);
        if ui
            .interact(tr, ui.id().with("now_title"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Parça sayfası", "Track page"))
            .clicked()
        {
            acts.push(Act::OpenTrack(t.clone()));
        }
        y += 32.0;
        let font = theme::regular(16.0);
        let ar = widgets::sliding(ui, pos2(left, y), t.artist(), font, p.secondary, side, hov);
        if ui
            .interact(ar, ui.id().with("now_artist"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            acts.push(Act::Artist(t.clone()));
        }
        y += 34.0;
        let mut x = left;
        let liked = self.is_liked(t.id);
        let id = ui.id();
        if small_btn(
            ui,
            &mut x,
            y,
            if liked { Icon::Heart } else { Icon::HeartLine },
            t!("Beğen", "Like"),
            liked,
            id.with("now_like"),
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
            id.with("now_add"),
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
            id.with("now_radio"),
        )
        .on_hover_text(t!(
            "Buna benzeyenlerden bitmeyen bir sıra",
            "An endless queue of tracks like this"
        ))
        .clicked()
        {
            acts.push(Act::Radio(t.clone()));
        }
        let more = small_btn(ui, &mut x, y, Icon::More, "", false, id.with("now_more"));
        let popup = id.with("now_more_pop");
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        egui::popup_above_or_below_widget(
            ui,
            popup,
            &more,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| self.track_menu(ui, t, None, acts),
        );
    }

    /// Sağ panel: sekmeler + içerik
    fn now_side(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track, acts: &mut Vec<Act>) {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(Layout::top_down(Align::Min)),
        );
        let ui = &mut child;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (tab, name) in [
                (NowTab::Lyrics, t!("Sözler", "Lyrics")),
                (NowTab::Queue, t!("Sıradaki", "Up next")),
                (NowTab::Related, t!("Benzer", "Related")),
                (NowTab::Comments, t!("Yorumlar", "Comments")),
                (NowTab::Versions, t!("Hâlleri", "Versions")),
                (NowTab::Set, t!("Set", "Set")),
            ] {
                if tab == NowTab::Set && self.now.tab != tab && !self.has_chapters() {
                    continue;
                }
                // YouTube Music'te yorum yok
                if tab == NowTab::Comments && self.now.tab != tab && self.current().is_some_and(Track::is_yt)
                {
                    continue;
                }
                if widgets::chip(ui, name, self.now.tab == tab).clicked() {
                    self.now.tab = tab;
                }
            }
        });
        ui.add_space(12.0);
        match self.now.tab {
            NowTab::Lyrics => self.lyrics_view(ui, t),
            NowTab::Queue => self.queue_list(ui),
            NowTab::Set => self.set_tab(ui, t, acts),
            NowTab::Versions => self.versions_body(ui, t, acts),
            NowTab::Related => {
                let state = self.now.related.take();
                egui::ScrollArea::vertical()
                    .id_salt("now_related")
                    .auto_shrink(false)
                    .show(ui, |ui| match &state {
                        Some((_, Lazy::Ready(list))) => {
                            let list = self.wanted(list.clone());
                            for i in 0..list.len() {
                                self.side_track(ui, &list, i, acts);
                            }
                            if list.is_empty() {
                                note(ui, t!("Benzer parça bulunamadı.", "No related tracks."));
                            }
                        }
                        Some((_, Lazy::Failed(e))) => note(ui, e),
                        _ => {
                            ui.vertical_centered(|ui| ui.spinner());
                        }
                    });
                self.now.related = state;
            }
            NowTab::Comments => {
                let state = self.now.comments.take();
                egui::ScrollArea::vertical()
                    .id_salt("now_comments")
                    .auto_shrink(false)
                    .show(ui, |ui| match &state {
                        Some((_, Lazy::Ready(list))) => {
                            for c in list {
                                self.comment_row(ui, c, t, acts);
                            }
                            if list.is_empty() {
                                note(ui, t!("Henüz yorum yok.", "No comments yet."));
                            }
                        }
                        Some((_, Lazy::Failed(e))) => note(ui, e),
                        _ => {
                            ui.vertical_centered(|ui| ui.spinner());
                        }
                    });
                self.now.comments = state;
            }
        }
    }
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(14.0).color(theme::p().secondary));
}
