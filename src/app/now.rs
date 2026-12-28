//! Rust, app/now.rs, "Şimdi çalıyor" ekranı — kapağın renklerinden canlı arka plan, solda büyük kapak ve eylemler,
//! sağda sözler / sıradaki / benzer parçalar / yorumlar. Alt çubuk yerinde kalır; F11 tam ekran.

use super::pages::{like_tip, small_btn, Act};
use super::widgets::{self, one_line};
use super::{App, Msg};
use crate::icons::{self, Icon};
use crate::sc::{Comment, Track};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Frame, Layout, Rect, RichText, Sense};

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum NowTab {
    #[default]
    Lyrics,
    Queue,
    Related,
    Comments,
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
    /// geri tuşuyla kapandı: ileri tuşu yeniden açar
    pub reopen: bool,
    pub related: Option<(u64, Lazy<Track>)>,
    pub comments: Option<(u64, Lazy<Comment>)>,
}

impl App {
    pub(super) fn open_now(&mut self, tab: NowTab) {
        self.now.open = true;
        self.now.tab = tab;
        self.now.cover_only = false;
        if tab == NowTab::Queue {
            self.queue_open = false;
        }
    }

    pub(super) fn close_now(&mut self) {
        self.close_karaoke();
        self.now.open = false;
        self.set_fullscreen(false);
    }

    pub(super) fn toggle_now(&mut self) {
        if self.now.open {
            self.close_now();
        } else {
            self.now.open = true;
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
            NowTab::Queue | NowTab::Set => {}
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

    pub(super) fn now_view(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        self.now_fetch();
        let mut acts = Vec::new();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                // altta müzikle oynayan hafif çubuklar
                if self.is_playing() {
                    let bands = self.viz_bands.clone();
                    widgets::draw_spectrum(
                        ui.painter(),
                        Rect::from_min_max(pos2(full.left(), full.bottom() - 90.0), full.max),
                        &bands,
                        theme::fade(p.text, 0.07),
                        6.0,
                    );
                }
                self.now_top(ui, full);
                let body = Rect::from_min_max(full.min + vec2(0.0, 48.0), full.max);
                let Some(t) = self.current().cloned() else {
                    ui.painter().text(
                        body.center(),
                        Align2::CENTER_CENTER,
                        t!(
                            "Bir parça çal; kapağı ve sözleri burada görünsün",
                            "Play something to see its cover and lyrics here"
                        ),
                        theme::regular(17.0),
                        p.secondary,
                    );
                    return;
                };
                let two = body.width() > 860.0 && !self.now.cover_only;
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

    fn now_top(&mut self, ui: &mut egui::Ui, full: Rect) {
        let p = theme::p();
        let bar = Rect::from_min_size(full.min + vec2(18.0, 8.0), vec2(full.width() - 36.0, 36.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let ui = &mut child;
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
            if icons::button(ui, Icon::Expand, 32.0, self.now.cover_only)
                .on_hover_text(t!("Yalnızca kapak", "Artwork only"))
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
        let art = Rect::from_center_size(
            pos2(r.center().x, top + side / 2.0),
            vec2(side, side) * (0.955 + 0.045 * k),
        );
        widgets::shadow(ui.painter(), art, 16.0, 60.0, 150);
        let small = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
        let big = t.art_url("t500x500").and_then(|u| self.art_tex(&u));
        match big.or(small) {
            Some(tex) => egui::Image::new((tex, art.size()))
                .rounding(16.0)
                .paint_at(ui, art),
            None => widgets::art(ui, art, None, t.id, 16.0, false),
        }
        let left = art.left();
        let mut y = top + side + 18.0;
        let mut tx = left;
        if t.is_explicit() {
            tx += widgets::explicit_badge(ui.painter(), pos2(tx, y + 14.0));
        }
        let g = one_line(ui, t.title(), theme::bold(23.0), p.text, side - (tx - left));
        let tr = Rect::from_min_size(pos2(tx, y), g.size());
        ui.painter().galley(tr.min, g, p.text);
        if ui
            .interact(tr, ui.id().with("now_title"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Parça sayfası", "Track page"))
            .clicked()
        {
            acts.push(Act::OpenTrack(t.clone()));
        }
        y += 32.0;
        let g = one_line(ui, t.artist(), theme::regular(16.0), p.secondary, side);
        let ar = Rect::from_min_size(pos2(left, y), g.size());
        ui.painter().galley(ar.min, g, p.secondary);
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
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (tab, name) in [
                (NowTab::Lyrics, t!("Sözler", "Lyrics")),
                (NowTab::Queue, t!("Sıradaki", "Up next")),
                (NowTab::Related, t!("Benzer", "Related")),
                (NowTab::Comments, t!("Yorumlar", "Comments")),
                (NowTab::Set, t!("Set", "Set")),
            ] {
                if tab == NowTab::Set && self.now.tab != tab && !self.has_chapters() {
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
