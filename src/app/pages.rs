//! Rust, app/pages.rs, orta alan — Ana Sayfa, parça listesi (başlık + eylemler + tablo), kart ızgarası, görselleştirici

use super::widgets::{self, one_line};
use super::{App, ArtKind, View, QUICK_TAGS};
use crate::icons::{self, Icon};
use crate::sc::{Entry, EntryKind, Library, Track};
use crate::theme;
use crate::util::{fmt_count, fmt_time};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Frame, Margin, Rect, RichText, Sense};

const HEADER_H: f32 = 300.0;
const ACTIONS_H: f32 = 96.0;
const TABLE_HEAD_H: f32 = 40.0;
const GRID_CARD: f32 = 190.0;

enum RowAct {
    Play(usize),
    Select(u64),
    PlayNext(Track),
    AddQueue(Track),
    Artist(Track),
    Copy(String),
    Open(Option<String>, &'static str),
}

impl App {
    pub(super) fn central(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(p.sidebar).inner_margin(Margin::same(8.0)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                // içerik kartı (yuvarlak köşe, üstte sayfa rengine göre gradyan)
                ui.painter().rect_filled(full, 8.0, p.bg);
                let tint = self.page_tint();
                let grad = Rect::from_min_max(full.min, pos2(full.right(), full.top() + 340.0));
                widgets::vgradient(ui.painter(), grad.shrink2(vec2(0.0, 0.0)), tint, p.bg);
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(vec2(16.0, 8.0))));
                self.topbar(&mut inner);
                inner.add_space(4.0);
                match self.page.view {
                    View::Home => self.home(&mut inner),
                    View::Tracks => self.tracks_page(&mut inner),
                    View::Entries => self.entries_page(&mut inner),
                    View::Settings => self.settings_page(&mut inner),
                    View::Visualizer => self.visualizer_page(&mut inner),
                }
            });
    }

    /// Sayfanın üst gradyan rengi (kapaktan ya da vurgu renginden)
    fn page_tint(&self) -> Color32 {
        let p = theme::p();
        let base = match self.page.view {
            View::Tracks | View::Entries => match self.page.art_kind {
                ArtKind::Likes | ArtKind::Feed | ArtKind::Search => theme::darken(p.accent, 0.8),
                _ => {
                    let from_art = self
                        .settings
                        .art_color
                        .then(|| self.page.art.as_deref().and_then(|u| self.art_tint(u)))
                        .flatten();
                    from_art.unwrap_or_else(|| theme::darken(p.accent, 0.6))
                }
            },
            View::Visualizer => theme::darken(p.accent, 0.5),
            _ => {
                let cur = self.current().and_then(|t| t.art_url("t500x500"));
                cur.as_deref()
                    .and_then(|u| self.art_tint(u))
                    .filter(|_| self.settings.art_color)
                    .unwrap_or(theme::darken(p.accent, 0.45))
            }
        };
        if p.dark {
            theme::darken(base, 0.75)
        } else {
            theme::mix(base, Color32::WHITE, 0.55)
        }
    }

    // ---------- Ana Sayfa ----------

    fn home(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        egui::ScrollArea::vertical()
            .id_salt("home")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(12.0);
                ui.label(RichText::new(greeting()).font(theme::bold(30.0)).color(p.text));
                ui.add_space(14.0);

                // hızlı kutular (2 sütun)
                let mut tiles: Vec<(Icon, String, Option<String>, u64)> = Vec::new();
                if self.me.is_some() {
                    tiles.push((Icon::Heart, t!("Beğenilenler", "Liked tracks").into(), None, 1));
                    tiles.push((Icon::Feed, t!("Akış", "Feed").into(), None, 2));
                    for e in self.lib_playlists.iter().take(6) {
                        tiles.push((
                            Icon::Library,
                            e.title.clone(),
                            e.art_url.clone(),
                            super::entry_id(e),
                        ));
                    }
                }
                let mut clicked_tile: Option<usize> = None;
                if !tiles.is_empty() {
                    let cols = if ui.available_width() > 900.0 { 4 } else { 2 };
                    let gap = 10.0;
                    let tw = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
                    for row in tiles.chunks(cols).enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (k, (icon, title, art, seed)) in row.1.iter().enumerate() {
                                let idx = row.0 * cols + k;
                                let (r, resp) = ui.allocate_exact_size(vec2(tw, 64.0), Sense::click());
                                let fill = if resp.hovered() {
                                    p.surface_hi
                                } else {
                                    theme::mix(p.bg, p.surface, 0.8)
                                };
                                ui.painter().rect_filled(r, 6.0, fill);
                                let ar = Rect::from_min_size(r.min, vec2(64.0, 64.0));
                                if art.is_some() {
                                    let tex = art.as_deref().and_then(|u| self.art_tex(u));
                                    widgets::art(ui, ar, tex, *seed, 6.0, false);
                                } else {
                                    widgets::special_art(ui.painter(), ar, *icon, 6.0);
                                }
                                let tx = ar.right() + 14.0;
                                ui.painter().galley(
                                    pos2(tx, r.center().y - 9.0),
                                    one_line(ui, title, theme::bold(15.0), p.text, r.right() - tx - 60.0),
                                    p.text,
                                );
                                if resp.hovered() {
                                    let pr = Rect::from_center_size(
                                        pos2(r.right() - 30.0, r.center().y),
                                        vec2(40.0, 40.0),
                                    );
                                    ui.painter().circle_filled(pr.center(), 20.0, p.accent);
                                    icons::paint(
                                        ui.painter(),
                                        Icon::Play,
                                        Rect::from_center_size(
                                            pr.center() + vec2(2.0, 0.0),
                                            vec2(14.0, 16.0),
                                        ),
                                        p.on_accent,
                                    );
                                }
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    clicked_tile = Some(idx);
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                }
                if let Some(i) = clicked_tile {
                    match i {
                        0 => self.open_library(Library::Likes),
                        1 => self.open_library(Library::Feed),
                        n => {
                            if let Some(e) = self.lib_playlists.get(n - 2).cloned() {
                                self.open_entry(e);
                            }
                        }
                    }
                    return;
                }

                ui.add_space(18.0);
                ui.label(
                    RichText::new(t!("Keşfet", "Browse"))
                        .font(theme::bold(22.0))
                        .color(p.text),
                );
                ui.add_space(10.0);
                let mut pick: Option<&str> = None;
                let cols = ((ui.available_width() + 16.0) / (GRID_CARD + 16.0))
                    .floor()
                    .max(2.0) as usize;
                let cw = (ui.available_width() - 16.0 * (cols as f32 - 1.0)) / cols as f32;
                for chunk in QUICK_TAGS.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        for tag in chunk {
                            let (r, resp) = ui.allocate_exact_size(vec2(cw, cw * 0.55), Sense::click());
                            let seed = tag
                                .bytes()
                                .fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64));
                            let c = widgets::placeholder(seed);
                            ui.painter().rect_filled(
                                r,
                                8.0,
                                if resp.hovered() {
                                    theme::mix(c, Color32::WHITE, 0.1)
                                } else {
                                    c
                                },
                            );
                            ui.painter().text(
                                r.left_top() + vec2(16.0, 14.0),
                                Align2::LEFT_TOP,
                                *tag,
                                theme::bold(20.0),
                                Color32::WHITE,
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                pick = Some(tag);
                            }
                        }
                    });
                    ui.add_space(16.0);
                }
                if let Some(tag) = pick {
                    self.query = tag.to_owned();
                    self.submit_search();
                }
                if self.me.is_none() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t!(
                            "Beğenilerin ve playlist'lerin için giriş yap.",
                            "Sign in for your likes and playlists."
                        ))
                        .color(p.secondary),
                    );
                }
            });
    }

    // ---------- parça listesi sayfası ----------

    fn tracks_page(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let compact = self.settings.compact;
        let row_h = if compact { 36.0 } else { 56.0 };
        let filter = self.page.filter.to_lowercase();
        let idx: Vec<usize> = (0..self.page.tracks.len())
            .filter(|&i| {
                filter.is_empty() || {
                    let t = &self.page.tracks[i];
                    t.title().to_lowercase().contains(&filter) || t.artist().to_lowercase().contains(&filter)
                }
            })
            .collect();
        let top_h = HEADER_H + ACTIONS_H + TABLE_HEAD_H;
        let total = top_h + idx.len() as f32 * row_h + 80.0;
        let mut acts: Vec<RowAct> = Vec::new();
        let mut near_end = false;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("tracks", self.back_stack.len()))
            .auto_shrink(false);
        if std::mem::take(&mut self.scroll_reset) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show_viewport(ui, |ui, viewport| {
            ui.set_height(total);
            let origin = ui.max_rect().min;
            let width = ui.max_rect().width();

            // başlık
            let head = Rect::from_min_size(origin, vec2(width, HEADER_H));
            if viewport.min.y < HEADER_H {
                self.page_header(ui, head);
            }
            // eylemler
            let act_rect = Rect::from_min_size(origin + vec2(0.0, HEADER_H), vec2(width, ACTIONS_H));
            self.page_actions(ui, act_rect);
            // tablo başlığı
            let th = Rect::from_min_size(
                origin + vec2(0.0, HEADER_H + ACTIONS_H),
                vec2(width, TABLE_HEAD_H),
            );
            table_head(ui, th, self.me.is_some());

            // satırlar (yalnızca görünenler)
            let first = (((viewport.min.y - top_h) / row_h).floor().max(0.0)) as usize;
            let last = ((((viewport.max.y - top_h) / row_h).ceil()).max(0.0) as usize).min(idx.len());
            for (n, &i) in idx.iter().enumerate().take(last).skip(first) {
                let r = Rect::from_min_size(origin + vec2(0.0, top_h + n as f32 * row_h), vec2(width, row_h));
                self.track_row(ui, r, n, i, compact, &mut acts);
            }
            near_end = last + 8 >= idx.len() && filter.is_empty();
            if self.searching {
                let y = top_h + idx.len() as f32 * row_h + 20.0;
                ui.put(
                    Rect::from_center_size(origin + vec2(width / 2.0, y), vec2(24.0, 24.0)),
                    egui::Spinner::new(),
                );
            } else if idx.is_empty() {
                let y = top_h + 30.0;
                let msg = if filter.is_empty() {
                    t!("Burada parça yok", "No tracks here")
                } else {
                    t!("Eşleşen parça yok", "No matching tracks")
                };
                ui.painter().text(
                    origin + vec2(width / 2.0, y),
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
        for a in acts {
            match a {
                RowAct::Play(i) => self.play_page(i),
                RowAct::Select(id) => self.selected = Some(id),
                RowAct::PlayNext(t) => self.play_next_track(t),
                RowAct::AddQueue(t) => self.add_to_queue(t),
                RowAct::Artist(t) => self.open_artist_of(&t),
                RowAct::Copy(s) => self.copy(s),
                RowAct::Open(u, what) => self.open_on_soundcloud(u, what),
            }
        }
    }

    fn page_header(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let art_s = 232.0;
        let art = Rect::from_min_size(
            pos2(r.left() + 8.0, r.bottom() - art_s - 16.0),
            vec2(art_s, art_s),
        );
        // gölge
        ui.painter().rect_filled(
            art.translate(vec2(0.0, 6.0)).expand(4.0),
            8.0,
            Color32::from_black_alpha(60),
        );
        match self.page.art_kind {
            ArtKind::Likes => widgets::special_art(ui.painter(), art, Icon::Heart, 6.0),
            ArtKind::Feed => widgets::special_art(ui.painter(), art, Icon::Feed, 6.0),
            ArtKind::Search => widgets::special_art(ui.painter(), art, Icon::Search, 6.0),
            kind => {
                let url = self
                    .page
                    .art
                    .clone()
                    .or_else(|| self.page.tracks.first().and_then(|t| t.art_url("t500x500")));
                let tex = url.as_deref().and_then(|u| self.art_tex(u));
                let seed = self.page.title.len() as u64 * 7919;
                widgets::art(ui, art, tex, seed, 6.0, kind == ArtKind::Round);
            }
        }
        let tx = art.right() + 24.0;
        let tw = r.right() - tx - 8.0;
        ui.painter().text(
            pos2(tx, art.top() + 70.0),
            Align2::LEFT_BOTTOM,
            &self.page.label,
            theme::regular(14.0),
            p.text,
        );
        // başlık: sığana kadar küçült
        let mut size = 72.0;
        let title = self.page.title.clone();
        let mut galley = one_line(ui, &title, theme::bold(size), p.text, tw);
        while galley.size().x >= tw - 2.0 && size > 28.0 {
            size -= 8.0;
            galley = one_line(ui, &title, theme::bold(size), p.text, tw);
        }
        ui.painter().galley(pos2(tx, art.top() + 76.0), galley, p.text);
        // meta: kişi • N parça, süre
        let n = self.page.tracks.len();
        let total_ms: u64 = self.page.tracks.iter().map(Track::duration_ms).sum();
        let mut meta = String::new();
        if let Some(me) = &self.me {
            if matches!(self.page.art_kind, ArtKind::Likes | ArtKind::Feed) {
                meta.push_str(&me.username);
                meta.push_str(" • ");
            }
        }
        meta.push_str(&tf!("{} parça, {}", "{} tracks, {}", n, long_duration(total_ms)));
        if self.page.more.is_some() {
            meta.push('+');
        }
        ui.painter().galley(
            pos2(tx, art.bottom() - 18.0),
            one_line(ui, &meta, theme::regular(14.0), p.secondary, tw),
            p.secondary,
        );
    }

    fn page_actions(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let playing_page = self.queue_is_page() && self.is_playing();
        let play_rect = Rect::from_center_size(pos2(r.left() + 36.0, r.center().y), vec2(58.0, 58.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(play_rect));
        if icons::round_button(
            &mut child,
            if playing_page { Icon::Pause } else { Icon::Play },
            58.0,
            p.accent,
            p.on_accent,
        )
        .clicked()
        {
            self.play_page_all();
        }
        let shuf = Rect::from_center_size(pos2(play_rect.right() + 36.0, r.center().y), vec2(40.0, 40.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(shuf));
        if icons::button(&mut child, Icon::Shuffle, 40.0, self.shuffle)
            .on_hover_text(t!("Karıştır", "Shuffle"))
            .clicked()
        {
            self.shuffle = !self.shuffle;
            self.save_settings();
        }
        let more = Rect::from_center_size(pos2(shuf.right() + 30.0, r.center().y), vec2(40.0, 40.0));
        let resp = ui.interact(more, ui.id().with("page_more"), Sense::click());
        icons::paint(
            ui.painter(),
            Icon::More,
            more.shrink(10.0),
            if resp.hovered() { p.text } else { p.secondary },
        );
        let link = self.page.link.clone();
        let titles: String = self.page.title.clone();
        let mut act: Option<u8> = None;
        let popup_id = ui.id().with("page_more_popup");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup_id));
        }
        egui::popup_below_widget(
            ui,
            popup_id,
            &resp,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(200.0);
                if ui.button(t!("Bağlantıyı kopyala", "Copy link")).clicked() {
                    act = Some(0);
                    ui.close_menu();
                }
                if ui.button(t!("SoundCloud'da aç", "Open on SoundCloud")).clicked() {
                    act = Some(1);
                    ui.close_menu();
                }
                if ui.button(t!("Tümünü sıraya ekle", "Add all to queue")).clicked() {
                    act = Some(2);
                    ui.close_menu();
                }
            },
        );
        match act {
            Some(0) => {
                if let Some(l) = link {
                    self.copy(l);
                } else {
                    self.copy(titles);
                }
            }
            Some(1) => self.open_on_soundcloud(link, t!("Sayfayı görmek", "view the page")),
            Some(2) => {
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
            _ => {}
        }
        // sağda filtre
        let fr = Rect::from_min_size(pos2(r.right() - 230.0, r.center().y - 18.0), vec2(220.0, 36.0));
        ui.painter().rect_filled(fr, 18.0, p.surface);
        icons::paint(
            ui.painter(),
            Icon::Search,
            Rect::from_center_size(pos2(fr.left() + 18.0, fr.center().y), vec2(14.0, 14.0)),
            p.secondary,
        );
        ui.put(
            Rect::from_min_max(
                pos2(fr.left() + 34.0, fr.top() + 3.0),
                pos2(fr.right() - 10.0, fr.bottom() - 3.0),
            ),
            egui::TextEdit::singleline(&mut self.page.filter)
                .frame(false)
                .vertical_align(Align::Center)
                .hint_text(t!("Filtrele", "Filter")),
        );
    }

    fn track_row(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        n: usize,
        i: usize,
        compact: bool,
        acts: &mut Vec<RowAct>,
    ) {
        let p = theme::p();
        let t = self.page.tracks[i].clone();
        let resp = ui.interact(r, ui.id().with(("row", i)), Sense::click());
        let is_cur = self.current_id() == Some(t.id) && self.queue_is_page();
        let selected = self.selected == Some(t.id);
        if selected {
            ui.painter().rect_filled(r, 4.0, p.surface_hi);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 4.0, p.surface);
        }
        let cy = r.center().y;
        let cols = Columns::new(r, self.me.is_some());
        // #
        let num = Rect::from_center_size(pos2(cols.num, cy), vec2(16.0, 16.0));
        if resp.hovered() && t.is_playable() {
            let ic = if is_cur && self.is_playing() {
                Icon::Pause
            } else {
                Icon::Play
            };
            let h = ui.interact(num.expand(6.0), ui.id().with(("rowplay", i)), Sense::click());
            icons::paint(ui.painter(), ic, num.shrink(2.0), p.text);
            if h.clicked() {
                acts.push(RowAct::Play(i));
            }
        } else if is_cur && self.is_playing() {
            widgets::eq_bars(ui.painter(), num, ui.input(|i| i.time), p.accent, true);
        } else {
            let c = if is_cur { p.accent } else { p.secondary };
            ui.painter().text(
                num.center(),
                Align2::CENTER_CENTER,
                (n + 1).to_string(),
                theme::regular(15.0),
                c,
            );
        }
        // başlık sütunu
        let mut x = cols.title;
        if !compact {
            let ar = Rect::from_min_size(pos2(x, cy - 20.0), vec2(40.0, 40.0));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, ar, tex, t.id, 4.0, false);
            x = ar.right() + 12.0;
        }
        let tw = cols.plays - x - 16.0;
        let title_color = if !t.is_playable() {
            p.faint
        } else if is_cur {
            p.accent
        } else {
            p.text
        };
        if compact {
            let line = format!("{} — {}", t.title(), t.artist());
            ui.painter().galley(
                pos2(x, cy - 9.0),
                one_line(ui, &line, theme::regular(15.0), title_color, tw),
                title_color,
            );
        } else {
            ui.painter().galley(
                pos2(x, cy - 19.0),
                one_line(ui, t.title(), theme::regular(16.0), title_color, tw),
                title_color,
            );
            let mut sub = t.artist().to_owned();
            if !t.is_playable() {
                sub = format!(
                    "{} · {}",
                    if t.is_drm_only() {
                        "DRM"
                    } else {
                        t!("format yok", "no format")
                    },
                    sub
                );
            } else if t.is_preview() {
                sub = format!("{} · {}", t!("önizleme", "preview"), sub);
            }
            ui.painter().galley(
                pos2(x, cy + 2.0),
                one_line(ui, &sub, theme::regular(14.0), p.secondary, tw),
                p.secondary,
            );
        }
        // dinlenme
        if let Some(pc) = t.playback_count {
            ui.painter().text(
                pos2(cols.plays, cy),
                Align2::LEFT_CENTER,
                fmt_count(pc),
                theme::regular(14.0),
                p.secondary,
            );
        }
        // tarih
        ui.painter().text(
            pos2(cols.date, cy),
            Align2::LEFT_CENTER,
            t.date(),
            theme::regular(14.0),
            p.secondary,
        );
        // kalp
        let mut hit = false;
        if let Some(hx) = cols.heart {
            let liked = self.liked.contains(&t.id);
            if liked || resp.hovered() {
                let hr = Rect::from_center_size(pos2(hx, cy), vec2(26.0, 26.0));
                let color = if liked { p.accent } else { p.secondary };
                let h = widgets::hit_icon(
                    ui,
                    hr,
                    ui.id().with(("heart", i)),
                    Icon::Heart,
                    color,
                    if liked { p.accent } else { p.text },
                )
                .on_hover_text(if liked {
                    t!(
                        "Beğendin · kaldırmak için SoundCloud'da aç",
                        "Liked · open on SoundCloud to unlike"
                    )
                } else {
                    t!("SoundCloud'da beğen", "Like on SoundCloud")
                });
                hit = h.hovered();
                if h.clicked() {
                    acts.push(RowAct::Open(t.permalink_url.clone(), t!("Beğenmek", "like it")));
                }
            }
        }
        // süre
        ui.painter().text(
            pos2(cols.dur, cy),
            Align2::RIGHT_CENTER,
            fmt_time(t.duration_ms()),
            theme::regular(14.0),
            p.secondary,
        );

        if resp.double_clicked() && !hit {
            acts.push(RowAct::Play(i));
        } else if resp.clicked() && !hit {
            acts.push(RowAct::Select(t.id));
        }
        let tt = t.clone();
        resp.context_menu(|ui| {
            ui.set_min_width(220.0);
            if ui.button(t!("Çal", "Play")).clicked() {
                acts.push(RowAct::Play(i));
                ui.close_menu();
            }
            if ui.button(t!("Sıradaki olarak çal", "Play next")).clicked() {
                acts.push(RowAct::PlayNext(tt.clone()));
                ui.close_menu();
            }
            if ui.button(t!("Sıraya ekle", "Add to queue")).clicked() {
                acts.push(RowAct::AddQueue(tt.clone()));
                ui.close_menu();
            }
            ui.separator();
            if ui.button(t!("Sanatçıya git", "Go to artist")).clicked() {
                acts.push(RowAct::Artist(tt.clone()));
                ui.close_menu();
            }
            ui.menu_button(t!("Kopyala", "Copy"), |ui| {
                if ui.button(t!("Şarkı bağlantısı", "Song link")).clicked() {
                    acts.push(RowAct::Copy(tt.permalink_url.clone().unwrap_or_default()));
                    ui.close_menu();
                }
                if ui.button(t!("Şarkı adı", "Song title")).clicked() {
                    acts.push(RowAct::Copy(tt.title().to_owned()));
                    ui.close_menu();
                }
                if ui.button(t!("Sanatçı", "Artist")).clicked() {
                    acts.push(RowAct::Copy(tt.artist().to_owned()));
                    ui.close_menu();
                }
                if ui.button(t!("Sanatçı — Şarkı", "Artist — Song")).clicked() {
                    acts.push(RowAct::Copy(format!("{} — {}", tt.artist(), tt.title())));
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
                acts.push(RowAct::Open(tt.permalink_url.clone(), t!("Beğenmek", "like it")));
                ui.close_menu();
            }
            if ui
                .button(t!(
                    "Sanatçıyı takip et (SoundCloud'da)",
                    "Follow artist (on SoundCloud)"
                ))
                .clicked()
            {
                acts.push(RowAct::Open(tt.artist_url(), t!("Takip etmek", "follow")));
                ui.close_menu();
            }
        });
    }

    // ---------- kart ızgarası (playlist'ler, sanatçılar) ----------

    fn entries_page(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let mut open: Option<Entry> = None;
        let mut follow: Option<Option<String>> = None;
        let mut near_end = false;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("entries", self.back_stack.len()))
            .auto_shrink(false);
        if std::mem::take(&mut self.scroll_reset) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show(ui, |ui| {
            ui.add_space(24.0);
            ui.label(
                RichText::new(&self.page.title)
                    .font(theme::bold(32.0))
                    .color(p.text),
            );
            ui.add_space(18.0);
            let n = self.page.entries.len();
            let gap = 16.0;
            let cols = ((ui.available_width() + gap) / (GRID_CARD + gap))
                .floor()
                .max(2.0) as usize;
            let cw = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
            let entries = self.page.entries.clone();
            for (ri, chunk) in entries.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (k, e) in chunk.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(cw, cw + 74.0), Sense::click());
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 8.0, p.surface);
                        }
                        let round = matches!(e.kind, EntryKind::User(_));
                        let ar = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(cw - 24.0, cw - 24.0));
                        let tex = e
                            .art_url
                            .as_deref()
                            .map(|u| u.replacen("-t67x67.", "-t300x300.", 1))
                            .and_then(|u| self.art_tex(&u));
                        widgets::art(ui, ar, tex, super::entry_id(e), 6.0, round);
                        ui.painter().galley(
                            pos2(ar.left(), ar.bottom() + 10.0),
                            one_line(ui, &e.title, theme::bold(15.0), p.text, ar.width()),
                            p.text,
                        );
                        let mut sub_w = ar.width();
                        if let (EntryKind::User(uid), true) = (e.kind, self.me.is_some()) {
                            let follows = self.following.contains(&uid);
                            let label = if follows {
                                t!("Takiptesin", "Following")
                            } else {
                                t!("Takip et", "Follow")
                            };
                            let g = ui.painter().layout_no_wrap(
                                label.to_owned(),
                                theme::bold(11.0),
                                if follows { p.accent } else { p.text },
                            );
                            let br = Rect::from_min_size(
                                pos2(ar.right() - g.size().x - 16.0, ar.bottom() + 32.0),
                                vec2(g.size().x + 16.0, 22.0),
                            );
                            let h = ui
                                .interact(br, ui.id().with(("fol", ri, k)), Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            ui.painter().rect_stroke(
                                br,
                                11.0,
                                egui::Stroke::new(1.0_f32, if h.hovered() { p.text } else { p.faint }),
                            );
                            ui.painter().galley(br.center() - g.size() / 2.0, g, p.text);
                            if h.clicked() {
                                follow = Some(e.url.clone());
                            }
                            sub_w -= br.width() + 6.0;
                        }
                        let sub = if round {
                            t!("Sanatçı", "Artist").to_owned()
                        } else {
                            e.subtitle.clone()
                        };
                        ui.painter().galley(
                            pos2(ar.left(), ar.bottom() + 34.0),
                            one_line(ui, &sub, theme::regular(13.0), p.secondary, sub_w),
                            p.secondary,
                        );
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && follow.is_none()
                        {
                            open = Some(e.clone());
                        }
                    }
                });
                ui.add_space(gap);
                if (ri + 2) * cols >= n {
                    near_end = true;
                }
            }
            if self.searching {
                ui.vertical_centered(|ui| ui.spinner());
            } else if n == 0 {
                ui.label(RichText::new(t!("Burada bir şey yok", "Nothing here")).color(p.secondary));
            }
        });
        if near_end {
            self.load_more();
        }
        if let Some(u) = follow {
            self.open_on_soundcloud(u, t!("Takip etmek", "follow"));
        } else if let Some(e) = open {
            self.open_entry(e);
        }
    }

    // ---------- görselleştirici ----------

    fn visualizer_page(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let r = ui.available_rect_before_wrap();
        ui.allocate_rect(r, Sense::hover());
        let title = self
            .current()
            .map(|t| (t.title().to_owned(), t.artist().to_owned()));
        let spec = Rect::from_min_max(
            pos2(r.left() + 24.0, r.top() + 90.0),
            pos2(r.right() - 24.0, r.bottom() - 190.0),
        );
        if spec.height() > 40.0 {
            // ayna yansımalı spektrum
            let bands = self.viz_bands.clone();
            widgets::draw_spectrum(ui.painter(), spec, &bands, p.accent, 6.0);
            let refl = Rect::from_min_max(
                pos2(spec.left(), spec.bottom() + 4.0),
                pos2(spec.right(), spec.bottom() + spec.height() * 0.18),
            );
            let faded: Vec<f32> = bands.iter().map(|v| v * 0.18).collect();
            let shifted = Rect::from_min_max(
                pos2(refl.left(), refl.top()),
                pos2(refl.right(), refl.top() + refl.height()),
            );
            let n = faded.len() as f32;
            let bw = ((shifted.width() - 6.0 * (n - 1.0)) / n).max(1.0);
            for (i, v) in faded.iter().enumerate() {
                let x = shifted.left() + i as f32 * (bw + 6.0);
                let h = v / 0.18 * shifted.height();
                ui.painter().rect_filled(
                    Rect::from_min_max(pos2(x, shifted.top()), pos2(x + bw, shifted.top() + h)),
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
                ui.painter().text(
                    pos2(r.left() + 24.0, r.top() + 20.0),
                    Align2::LEFT_TOP,
                    t,
                    theme::bold(28.0),
                    p.text,
                );
                ui.painter().text(
                    pos2(r.left() + 24.0, r.top() + 56.0),
                    Align2::LEFT_TOP,
                    a,
                    theme::regular(16.0),
                    p.secondary,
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
        if !self.is_playing() && self.current().is_some() {
            ui.painter().text(
                pos2(r.right() - 24.0, r.top() + 24.0),
                Align2::RIGHT_TOP,
                t!("Duraklatıldı", "Paused"),
                theme::regular(14.0),
                p.secondary,
            );
        }
    }
}

/// Tablo sütunlarının x konumları
struct Columns {
    num: f32,
    title: f32,
    plays: f32,
    date: f32,
    heart: Option<f32>,
    dur: f32,
}

impl Columns {
    fn new(r: Rect, logged_in: bool) -> Self {
        let w = r.width();
        let dur = r.right() - 20.0;
        let heart = logged_in.then_some(dur - 64.0);
        let date = r.left() + w * 0.72;
        let plays = r.left() + w * 0.56;
        Self {
            num: r.left() + 24.0,
            title: r.left() + 52.0,
            plays,
            date,
            heart,
            dur,
        }
    }
}

fn table_head(ui: &egui::Ui, r: Rect, logged_in: bool) {
    let p = theme::p();
    let c = Columns::new(r, logged_in);
    let cy = r.center().y;
    let font = theme::regular(12.0);
    ui.painter().text(
        pos2(c.num, cy),
        Align2::CENTER_CENTER,
        "#",
        font.clone(),
        p.secondary,
    );
    ui.painter().text(
        pos2(c.title, cy),
        Align2::LEFT_CENTER,
        t!("BAŞLIK", "TITLE"),
        font.clone(),
        p.secondary,
    );
    ui.painter().text(
        pos2(c.plays, cy),
        Align2::LEFT_CENTER,
        t!("DİNLENME", "PLAYS"),
        font.clone(),
        p.secondary,
    );
    ui.painter().text(
        pos2(c.date, cy),
        Align2::LEFT_CENTER,
        t!("YAYIN TARİHİ", "RELEASED"),
        font,
        p.secondary,
    );
    icons::paint(
        ui.painter(),
        Icon::Clock,
        Rect::from_center_size(pos2(c.dur - 14.0, cy), vec2(16.0, 16.0)),
        p.secondary,
    );
    ui.painter().line_segment(
        [
            pos2(r.left() + 8.0, r.bottom() - 4.0),
            pos2(r.right() - 8.0, r.bottom() - 4.0),
        ],
        egui::Stroke::new(1.0_f32, p.outline),
    );
}

fn greeting() -> &'static str {
    use std::time::{SystemTime, UNIX_EPOCH};
    // yerel saat bilgisi olmadan kabaca: UTC+3 varsayımı yerine nötr selam
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let hour = ((secs / 3600) + 3) % 24;
    match hour {
        5..=11 => t!("Günaydın", "Good morning"),
        12..=17 => t!("Tünaydın", "Good afternoon"),
        _ => t!("İyi akşamlar", "Good evening"),
    }
}

fn long_duration(ms: u64) -> String {
    let mins = ms / 60_000;
    let (h, m) = (mins / 60, mins % 60);
    if h > 0 {
        tf!("{} sa {} dk", "{} hr {} min", h, m)
    } else {
        tf!("{} dk", "{} min", m)
    }
}
