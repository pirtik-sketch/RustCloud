//! Rust, app/lyricsview.rs, eş zamanlı sözler — çalan satır ortada kalır, söylendikçe dolar; satıra tıklayınca oraya sarar.
//! Zaman kaydırma ve elle arama sonucu parçaya özel saklanır (bkz. lyrics.rs).

use super::widgets::{self, one_line};
use super::{App, Msg};
use crate::icons::{self, Icon};
use crate::lyrics::{self, Lyrics, Stored};
use crate::reading;
use crate::sc::Track;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Align, Align2, Layout, Rect, RichText, Sense};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Kullanıcı kaydırınca bu süre boyunca kendiliğinden takip durur
const HANDS_OFF: Duration = Duration::from_secs(4);

#[derive(Default)]
pub(super) enum LyrState {
    #[default]
    Loading,
    Ready(Stored),
    Failed(String),
}

#[derive(Default)]
pub(super) struct LyricsView {
    pub id: Option<u64>,
    pub state: LyrState,
    scroll: f32,
    hands_off: Option<Instant>,
    /// elle arama penceresi
    search: Option<Search>,
    /// yabancı harfli satırların okunuşu; hangi sözlerin
    reading: Option<(u64, usize, Rc<Vec<String>>)>,
}

#[derive(Default)]
struct Search {
    q: String,
    busy: bool,
    found: Option<Result<Vec<Lyrics>, String>>,
}

impl App {
    /// Çalan parçanın sözlerini iste (değiştiyse)
    pub(super) fn ensure_lyrics(&mut self) {
        let Some(t) = self.current().cloned() else { return };
        if self.lyr.id == Some(t.id) {
            return;
        }
        self.lyr = LyricsView {
            id: Some(t.id),
            ..Default::default()
        };
        let sc = self.sc.clone();
        self.spawn(move || Msg::Lyrics {
            id: t.id,
            res: lyrics::load(&sc, &t, super::pages::now_unix()),
        });
    }

    pub(super) fn lyrics_ready(&mut self, id: u64, res: Result<Stored, String>) {
        if self.lyr.id == Some(id) {
            self.lyr.state = match res {
                Ok(s) => LyrState::Ready(s),
                Err(e) => LyrState::Failed(e),
            };
        }
    }

    /// Satırların Latin harfleriyle okunuşu; gerekmiyorsa boş
    fn reading_of(&mut self, l: &Lyrics) -> Rc<Vec<String>> {
        match &self.lyr.reading {
            Some((id, n, r)) if (*id, *n) == (l.id, l.lines.len()) => r.clone(),
            _ => {
                let lines = l.lines.iter().map(|x| x.text.as_str());
                let r = Rc::new(reading::lines(lines, !crate::i18n::en()));
                self.lyr.reading = Some((l.id, l.lines.len(), r.clone()));
                r
            }
        }
    }

    /// Satırların altına yazılacak okunuşlar (ayar kapalıysa boş)
    pub(super) fn shown_reading(&mut self, l: &Lyrics) -> Rc<Vec<String>> {
        if self.settings.lyrics_reading {
            self.reading_of(l)
        } else {
            Rc::default()
        }
    }

    pub(super) fn lyrics_found(&mut self, res: Result<Vec<Lyrics>, String>) {
        if let Some(s) = &mut self.lyr.search {
            s.busy = false;
            s.found = Some(res);
        }
    }

    pub(super) fn lyrics_view(&mut self, ui: &mut egui::Ui, t: &Track) {
        if self.lyr.search.is_some() {
            self.lyrics_search(ui, t);
            return;
        }
        let area = ui.available_rect_before_wrap();
        let state = std::mem::take(&mut self.lyr.state);
        match &state {
            LyrState::Loading => {
                ui.put(
                    Rect::from_center_size(area.center(), vec2(28.0, 28.0)),
                    egui::Spinner::new(),
                );
            }
            LyrState::Failed(e) => {
                self.lyrics_message(
                    ui,
                    area,
                    t,
                    t!("Sözler yüklenemedi", "Couldn't load the lyrics"),
                    e,
                );
            }
            LyrState::Ready(Stored { lyrics: None, .. }) => {
                self.lyrics_message(
                    ui,
                    area,
                    t,
                    t!("Bu parça için söz bulunamadı", "No lyrics found for this track"),
                    t!(
                        "SoundCloud adları karışık olabiliyor; elle aramayı dene.",
                        "SoundCloud titles can be messy; try searching by hand."
                    ),
                );
            }
            LyrState::Ready(Stored { lyrics: Some(l), .. }) if l.instrumental => {
                self.lyrics_message(
                    ui,
                    area,
                    t,
                    t!("Enstrümantal", "Instrumental"),
                    t!("Bu parçada söz yok; arkana yaslan.", "No words here; sit back."),
                );
            }
            LyrState::Ready(s) => {
                if let Some(l) = &s.lyrics {
                    self.lyrics_lines(ui, area, s, l);
                    self.lyrics_tools(ui, area, t, s, l);
                }
            }
        }
        // çizerken araçlar kaydı değiştirmiş olabilir
        if matches!(self.lyr.state, LyrState::Loading) {
            self.lyr.state = state;
        }
    }

    fn lyrics_message(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, title: &str, sub: &str) {
        let p = theme::p();
        let c = area.center();
        ui.painter().text(
            c - vec2(0.0, 44.0),
            Align2::CENTER_CENTER,
            title,
            theme::bold(20.0),
            p.text,
        );
        let g = ui.painter().layout(
            sub.to_owned(),
            theme::regular(14.0),
            p.secondary,
            (area.width() - 60.0).max(120.0),
        );
        ui.painter()
            .galley(pos2(c.x - g.size().x / 2.0, c.y - 22.0), g, p.secondary);
        let row = Rect::from_center_size(c + vec2(0.0, 48.0), vec2(300.0, 36.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        if widgets::accent_button(&mut child, t!("Elle ara", "Search by hand")).clicked() {
            self.open_lyrics_search(t);
        }
        if widgets::pill(&mut child, t!("Yeniden dene", "Try again"), false).clicked() {
            lyrics::write(t.id, &Stored::default()); // eski "yok" kaydı sayılmasın
            self.lyr.id = None;
        }
    }

    fn open_lyrics_search(&mut self, t: &Track) {
        let (artist, title) = t.scrobble_names();
        self.lyr.search = Some(Search {
            q: format!("{artist} {}", lyrics::clean_title(&title)),
            ..Default::default()
        });
        self.run_lyrics_search();
    }

    fn run_lyrics_search(&mut self) {
        let Some(s) = &mut self.lyr.search else { return };
        let q = s.q.trim().to_owned();
        if q.is_empty() || s.busy {
            return;
        }
        s.busy = true;
        s.found = None;
        let sc = self.sc.clone();
        self.spawn(move || Msg::LyricsSearch(lyrics::search(&sc, &q)));
    }

    /// Satırlar: çalan satır yaklaşık %40 yükseklikte durur
    fn lyrics_lines(&mut self, ui: &mut egui::Ui, area: Rect, s: &Stored, l: &Lyrics) {
        let p = theme::p();
        let size = self.settings.lyrics_size;
        let w = area.width() - 24.0;
        let ms = s.lyric_ms(self.pos_ms());
        let cur = if l.synced {
            lyrics::current_line(&l.lines, ms)
        } else {
            None
        };
        // satır yerleşimi (egui galerileri önbellekler)
        let gap = size * 0.62;
        let font = if l.synced {
            theme::bold(size)
        } else {
            theme::regular(size * 0.72)
        };
        let pad = if l.synced { area.height() * 0.4 } else { 12.0 };
        let reading = self.shown_reading(l);
        let small = theme::regular((size * if l.synced { 0.58 } else { 0.5 }).max(11.0));
        let mut y = pad;
        let rows: Vec<(f32, Arc<egui::Galley>, Option<Arc<egui::Galley>>)> = l
            .lines
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let text = if x.text.is_empty() { "♪" } else { x.text.as_str() };
                let g = ui.painter().layout(text.to_owned(), font.clone(), p.text, w);
                let at = y;
                y += g.size().y;
                let under = reading.get(i).filter(|r| !r.is_empty()).map(|r| {
                    let g = ui.painter().layout(r.clone(), small.clone(), p.text, w);
                    y += g.size().y;
                    g
                });
                y += if l.synced { gap } else { gap * 0.4 };
                (at, g, under)
            })
            .collect();
        let total = y + if l.synced { area.height() * 0.55 } else { 80.0 };

        let hovered = ui.rect_contains_pointer(area);
        if hovered && ui.input(|i| i.raw_scroll_delta.y != 0.0) {
            self.lyr.hands_off = Some(Instant::now());
        }
        let free = self.lyr.hands_off.is_some_and(|t| t.elapsed() < HANDS_OFF);
        let mut sa = egui::ScrollArea::vertical()
            .id_salt(("lyrics", l.id))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink(false);
        if l.synced && !free {
            let target = cur
                .and_then(|i| rows.get(i))
                .map_or(0.0, |(at, g, _)| at + g.size().y / 2.0 - area.height() * 0.4)
                .max(0.0);
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            let d = target - self.lyr.scroll;
            // uzak atlamada (sarma) hemen, yakında yumuşak
            if d.abs() > area.height() * 1.5 {
                self.lyr.scroll = target;
            } else {
                self.lyr.scroll += d * (1.0 - (-dt * 9.0).exp());
            }
            if d.abs() > 0.5 {
                ui.ctx().request_repaint();
            }
            sa = sa.vertical_scroll_offset(self.lyr.scroll);
        }
        let mut seek = None;
        let out = sa.show(ui, |ui| {
            ui.set_height(total);
            let origin = ui.max_rect().min;
            for (i, (at, g, under)) in rows.iter().enumerate() {
                let low = under.as_ref().map_or(0.0, |u| u.size().y);
                let whole = Rect::from_min_size(origin + vec2(12.0, *at), vec2(w, g.size().y + low));
                if !ui.is_rect_visible(whole) {
                    continue;
                }
                let r = whole.with_max_y(whole.bottom() - low);
                if !l.synced {
                    ui.painter().galley(r.min, g.clone(), p.text);
                    if let Some(u) = under {
                        ui.painter()
                            .galley_with_override_text_color(r.left_bottom(), u.clone(), p.secondary);
                    }
                    continue;
                }
                let resp = ui
                    .interact(
                        whole.expand2(vec2(8.0, gap * 0.4)),
                        ui.id().with(("lyr", i)),
                        Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.hovered() {
                    ui.painter().rect_filled(
                        whole.expand2(vec2(10.0, gap * 0.35)),
                        10.0,
                        theme::fade(p.text, 0.07),
                    );
                }
                if resp.clicked() {
                    seek = Some(l.lines[i].ms);
                }
                let dist = cur.map_or(3, |c| c.abs_diff(i));
                let dim = match dist {
                    0 => 0.42,
                    1 => 0.42,
                    2 => 0.34,
                    _ => 0.26,
                };
                let dim = if free || resp.hovered() { 0.6 } else { dim };
                ui.painter()
                    .galley_with_override_text_color(r.min, g.clone(), theme::fade(p.text, dim));
                if let Some(u) = under {
                    let k = if cur == Some(i) { 0.8 } else { dim };
                    ui.painter().galley_with_override_text_color(
                        r.left_bottom(),
                        u.clone(),
                        theme::fade(p.text, k),
                    );
                }
                if cur == Some(i) {
                    sweep(ui, r, g, lyrics::line_progress(&l.lines, i, ms), p.text);
                }
            }
        });
        if free || !l.synced {
            self.lyr.scroll = out.state.offset.y;
        }
        if let Some(ms) = seek {
            let at = s.track_ms(ms);
            self.lyr.hands_off = None;
            self.seek_ms(at);
        }
        if cur.is_some() && self.is_playing() {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }

    /// Altta: zaman kaydırma, yazı boyutu, elle arama (imleç paneldeyken)
    fn lyrics_tools(&mut self, ui: &mut egui::Ui, area: Rect, t: &Track, s: &Stored, l: &Lyrics) {
        let p = theme::p();
        if !ui.rect_contains_pointer(area) {
            return;
        }
        let r = Rect::from_min_max(pos2(area.left(), area.bottom() - 50.0), area.max);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r.shrink2(vec2(6.0, 9.0)))
                .layout(Layout::right_to_left(Align::Center)),
        );
        let ui = &mut child;
        ui.spacing_mut().item_spacing.x = 4.0;
        if l.synced
            && widgets::chip(ui, "Karaoke", false)
                .on_hover_text(t!(
                    "Bütün ekranda sözler, vokal kısık",
                    "Full-screen lyrics with the vocals turned down"
                ))
                .clicked()
        {
            self.open_karaoke();
        }
        if widgets::chip(ui, t!("Yanlış mı? Ara", "Wrong? Search"), false).clicked() {
            self.open_lyrics_search(t);
        }
        if !self.reading_of(l).is_empty()
            && widgets::chip(ui, t!("Okunuş", "Reading"), self.settings.lyrics_reading)
                .on_hover_text(t!(
                    "Satırların Latin harfleriyle okunuşu",
                    "How the lines are read, in Latin letters"
                ))
                .clicked()
        {
            self.settings.lyrics_reading = !self.settings.lyrics_reading;
            self.save_settings();
        }
        for (label, d) in [("A+", 2.0f32), ("A−", -2.0)] {
            if widgets::chip(ui, label, false)
                .on_hover_text(t!("Yazı boyutu", "Text size"))
                .clicked()
            {
                self.settings.lyrics_size = (self.settings.lyrics_size + d).clamp(16.0, 48.0);
                self.save_settings();
            }
        }
        if l.synced {
            if let Some(s) = offset_chips(ui, t.id, s) {
                self.lyr.state = LyrState::Ready(s);
            }
        } else {
            ui.label(
                RichText::new(t!("Zamanlı değil", "Not synced"))
                    .size(12.0)
                    .color(p.secondary),
            );
        }
    }

    /// LRCLIB'de elle arama
    fn lyrics_search(&mut self, ui: &mut egui::Ui, t: &Track) {
        let p = theme::p();
        let Some(mut s) = self.lyr.search.take() else {
            return;
        };
        let mut go = false;
        let mut close = false;
        widgets::hrow(ui, 36.0, |ui| {
            let e = ui.add(
                egui::TextEdit::singleline(&mut s.q)
                    .hint_text(t!("Sanatçı ve şarkı adı", "Artist and song"))
                    .margin(vec2(10.0, 8.0))
                    .desired_width((ui.available_width() - 170.0).max(120.0)),
            );
            go = e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            go |= widgets::accent_button(ui, t!("Ara", "Search")).clicked();
            close = widgets::pill(ui, t!("Vazgeç", "Cancel"), false).clicked();
        });
        ui.add_space(10.0);
        let mut chosen = None;
        match &s.found {
            _ if s.busy => {
                ui.vertical_centered(|ui| ui.spinner());
            }
            Some(Ok(list)) if list.is_empty() => {
                ui.label(
                    RichText::new(t!("Sonuç yok; daha kısa yaz.", "No results; try fewer words."))
                        .color(p.secondary),
                );
            }
            Some(Ok(list)) => {
                egui::ScrollArea::vertical()
                    .id_salt("lyr_search")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for (i, l) in list.iter().enumerate() {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(r, 10.0, p.surface);
                            }
                            icons::paint(
                                ui.painter(),
                                if l.synced { Icon::Lyrics } else { Icon::Queue },
                                Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(14.0, 14.0)),
                                if l.synced { p.accent } else { p.faint },
                            );
                            let x = r.left() + 42.0;
                            let w = r.width() - 150.0;
                            ui.painter().galley(
                                pos2(x, r.top() + 8.0),
                                one_line(ui, &l.track, theme::bold(14.0), p.text, w),
                                p.text,
                            );
                            ui.painter().galley(
                                pos2(x, r.top() + 28.0),
                                one_line(ui, &l.artist, theme::regular(12.0), p.secondary, w),
                                p.secondary,
                            );
                            let kind = if l.instrumental {
                                t!("enstrümantal", "instrumental")
                            } else if l.synced {
                                t!("zamanlı", "synced")
                            } else {
                                t!("düz metin", "plain")
                            };
                            ui.painter().text(
                                pos2(r.right() - 12.0, r.center().y),
                                Align2::RIGHT_CENTER,
                                format!("{kind} · {}", fmt_time((l.duration * 1000.0) as u64)),
                                theme::regular(12.0),
                                p.secondary,
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                chosen = Some(i);
                            }
                        }
                    });
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(p.secondary));
            }
            None => {}
        }
        if let (Some(i), Some(Ok(list))) = (chosen, &mut s.found) {
            let l = list.swap_remove(i);
            let st = lyrics::stored_for(t, Some(l), super::pages::now_unix());
            lyrics::write(t.id, &st);
            self.lyr.state = LyrState::Ready(st);
            return;
        }
        if !close {
            self.lyr.search = Some(s);
        }
        if go {
            self.run_lyrics_search();
        }
    }
}

/// Sözleri öne al / geciktir düğmeleri (sağdan sola dizilir). Değişen kayıt diske yazılıp döner.
pub(super) fn offset_chips(ui: &mut egui::Ui, id: u64, s: &Stored) -> Option<Stored> {
    let mut step = 0;
    if widgets::chip(ui, "+", false)
        .on_hover_text(t!(
            "Sözler geç kalıyorsa: 0,25 sn öne al",
            "Lyrics late? 0.25 s earlier"
        ))
        .clicked()
    {
        step = 250;
    }
    let label = format!("{:+.2}", s.offset_ms as f32 / 1000.0);
    if widgets::chip(ui, &label, false)
        .on_hover_text(t!(
            "Zaman kaydırma · tıkla: sıfırla",
            "Timing offset · click to reset"
        ))
        .clicked()
    {
        step = -s.offset_ms;
    }
    if widgets::chip(ui, "−", false)
        .on_hover_text(t!(
            "Sözler erkense: 0,25 sn geciktir",
            "Lyrics early? 0.25 s later"
        ))
        .clicked()
    {
        step = -250;
    }
    if step == 0 {
        return None;
    }
    let mut s = s.clone();
    s.offset_ms += step;
    lyrics::write(id, &s);
    Some(s)
}

/// Satırın söylenen kısmını parlak çiz: kırpma alanı harf sayısına göre ilerler
pub(super) fn sweep(ui: &egui::Ui, r: Rect, g: &Arc<egui::Galley>, progress: f32, c: egui::Color32) {
    let total: usize = g.rows.iter().map(|x| x.glyphs.len()).sum();
    let mut left = progress.clamp(0.0, 1.0) * total as f32;
    for row in &g.rows {
        if left <= 0.0 {
            return;
        }
        let n = row.glyphs.len() as f32;
        let f = if n > 0.0 { (left / n).min(1.0) } else { 1.0 };
        let rr = row.rect.translate(r.min.to_vec2());
        // yumuşak kenar: iki yarı saydam dilim + dolu kısım
        let edge = rr.left() + rr.width() * f;
        for (dx, a) in [(10.0f32, 0.35f32), (5.0, 0.6), (0.0, 1.0)] {
            let clip = Rect::from_min_max(
                pos2(rr.left() - 2.0, rr.top() - 4.0),
                pos2(
                    if f >= 1.0 { rr.right() + 4.0 } else { edge + dx },
                    rr.bottom() + 4.0,
                ),
            )
            .intersect(ui.clip_rect());
            ui.painter().with_clip_rect(clip).galley_with_override_text_color(
                r.min,
                g.clone(),
                theme::fade(c, a),
            );
        }
        left -= n;
    }
}
