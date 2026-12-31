//! Rust, app/lyricsview.rs, eş zamanlı sözler — çalan satır ortada kalır, söylendikçe dolar; satıra tıklayınca oraya sarar.
//! Zaman kaydırma ve elle arama sonucu parçaya özel saklanır (bkz. lyrics.rs). Satırların altında okunuş ve çeviri.

use super::widgets::{self, one_line};
use super::{App, Msg};
use crate::icons::{self, Icon};
use crate::lyrics::{self, Lyrics, Stored};
use crate::reading;
use crate::sc::Track;
use crate::theme;
use crate::translate::{self, Translated};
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
    /// satırların çevirisi; hangi sözlerin (translate::key)
    translated: Option<(u64, Tr)>,
}

/// Çevirinin durumu
enum Tr {
    Busy,
    /// liste boşsa söz zaten arayüzün dilinde
    Ready(Rc<Vec<String>>),
    Failed(String),
}

/// Satırların altındaki küçük yazılar: okunuş ve çeviri
#[derive(Default)]
pub(super) struct Under {
    reading: Rc<Vec<String>>,
    translated: Rc<Vec<String>>,
}

impl Under {
    /// i. satırın altına yazılacaklar; (yazı, çeviri mi)
    pub fn of(&self, i: usize) -> impl Iterator<Item = (&str, bool)> {
        [(&self.reading, false), (&self.translated, true)]
            .into_iter()
            .filter_map(move |(l, tr)| Some((l.get(i).filter(|t| !t.is_empty())?.as_str(), tr)))
    }
}

/// Satır altındaki yazının parlaklığı: söylenen satırda belirgin, diğerlerinde satırıyla birlikte sönük
pub(super) fn under_alpha(translated: bool, now: bool, dim: f32) -> f32 {
    match (now, translated) {
        (true, true) => 0.92,
        (true, false) => 0.7,
        (false, _) => dim,
    }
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
        if self.lyr.id != Some(id) {
            return;
        }
        self.lyr.state = match res {
            Ok(s) => {
                self.seek_words(id, &s);
                LyrState::Ready(s)
            }
            Err(e) => LyrState::Failed(e),
        };
    }

    /// Sözler yalnızca satır satır zamanlıysa kelime kelime zamanlısını arkadan ara
    fn seek_words(&self, id: u64, s: &Stored) {
        let now = super::pages::now_unix();
        let Some(of) = s.lyrics.as_ref().map(|l| l.id).filter(|_| s.wants_words(now)) else {
            return;
        };
        let (sc, s) = (self.sc.clone(), s.clone());
        self.spawn(move || Msg::LyricsWords {
            id,
            of,
            res: lyrics::find_words(&sc, &s, now),
        });
    }

    pub(super) fn lyrics_words(&mut self, id: u64, of: u64, res: Result<Stored, String>) {
        let (Ok(mut new), LyrState::Ready(s)) = (res, &mut self.lyr.state) else {
            return;
        };
        // bu arada parça değiştiyse, elle başka söz seçildiyse ya da kaydırıldıysa dokunma
        let same = s.lyrics.as_ref().is_some_and(|l| l.id == of) && s.offset_ms == new.offset_ms;
        if self.lyr.id == Some(id) && same {
            new.translated = s.translated.take();
            lyrics::write(id, &new);
            *s = new;
        }
    }

    pub(super) fn lyrics_translated(&mut self, id: u64, of: u64, res: Result<Translated, String>) {
        let waiting = matches!(&self.lyr.translated, Some((k, Tr::Busy)) if *k == of);
        if self.lyr.id != Some(id) || !waiting {
            return;
        }
        self.lyr.translated = Some(match res {
            Ok(t) => {
                let lines = Rc::new(t.lines.clone());
                if let LyrState::Ready(s) = &mut self.lyr.state {
                    s.translated = Some(t);
                    lyrics::write(id, s);
                }
                (of, Tr::Ready(lines))
            }
            Err(e) => (of, Tr::Failed(e)),
        });
    }

    /// Satırların arayüz dilindeki çevirisi; kayıtta yoksa istenir, gelene kadar boş
    fn translation_of(&mut self, s: &Stored, l: &Lyrics) -> Rc<Vec<String>> {
        let to = if crate::i18n::en() { "en" } else { "tr" };
        let of = translate::key(l.lines.iter().map(|x| x.text.as_str()), to);
        match &self.lyr.translated {
            Some((k, Tr::Ready(t))) if *k == of => return t.clone(),
            Some((k, _)) if *k == of => return Rc::default(),
            _ => {}
        }
        if let Some(t) = s.translated.as_ref().filter(|t| t.of == of) {
            let lines = Rc::new(t.lines.clone());
            self.lyr.translated = Some((of, Tr::Ready(lines.clone())));
            return lines;
        }
        let Some(id) = self.lyr.id else {
            return Rc::default();
        };
        self.lyr.translated = Some((of, Tr::Busy));
        let lines: Vec<String> = l.lines.iter().map(|x| x.text.clone()).collect();
        let sc = self.sc.clone();
        self.spawn(move || Msg::LyricsTranslated {
            id,
            of,
            res: translate::run(&sc, &lines, to),
        });
        Rc::default()
    }

    /// Çeviriyi aç/kapat düğmesi; üstüne gelince durumunu söyler
    pub(super) fn translate_chip(&mut self, ui: &mut egui::Ui) {
        let on = self.settings.lyrics_translate;
        let state = self.lyr.translated.as_ref().map(|(_, t)| t).filter(|_| on);
        let label = match state {
            Some(Tr::Busy) => t!("Çevriliyor…", "Translating…"),
            Some(Tr::Failed(_)) => t!("Çevrilemedi", "No translation"),
            _ => t!("Türkçesi", "Translation"),
        };
        let tip = match state {
            Some(Tr::Failed(e)) => tf!("{} · tıkla: yeniden dene", "{} · click to try again", e),
            Some(Tr::Ready(l)) if l.is_empty() => {
                t!("Bu söz zaten Türkçe", "These are already in English").into()
            }
            _ => t!(
                "Satırların altında Türkçesi. Açıkken sözler çevrilmek üzere Google'a gönderilir.",
                "English under each line. While on, the lyrics are sent to Google to be translated."
            )
            .to_owned(),
        };
        let retry = matches!(state, Some(Tr::Failed(_)));
        if widgets::chip(ui, label, on && !retry)
            .on_hover_text(tip)
            .clicked()
        {
            if retry {
                self.lyr.translated = None;
            } else {
                self.settings.lyrics_translate = !on;
                self.save_settings();
            }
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

    /// Satırların altına yazılacaklar (kapalı olan boş)
    pub(super) fn under_lines(&mut self, s: &Stored, l: &Lyrics) -> Under {
        let mut u = Under::default();
        if self.settings.lyrics_reading {
            u.reading = self.reading_of(l);
        }
        if self.settings.lyrics_translate {
            u.translated = self.translation_of(s, l);
        }
        u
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
        let size = self.settings.lyrics_size * self.lyrics_zoom();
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
        let under = self.under_lines(s, l);
        let small = theme::regular((size * if l.synced { 0.62 } else { 0.54 }).max(11.0));
        let mut y = pad;
        type Low = Vec<(Arc<egui::Galley>, bool)>;
        let rows: Vec<(f32, Arc<egui::Galley>, Low)> = l
            .lines
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let text = if x.text.is_empty() { "♪" } else { x.text.as_str() };
                let g = ui.painter().layout(text.to_owned(), font.clone(), p.text, w);
                let at = y;
                y += g.size().y;
                let low = under
                    .of(i)
                    .map(|(t, tr)| {
                        let g = ui.painter().layout(t.to_owned(), small.clone(), p.text, w);
                        y += g.size().y;
                        (g, tr)
                    })
                    .collect();
                y += if l.synced { gap } else { gap * 0.4 };
                (at, g, low)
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
        // alttaki düğmeler görününce altlarında kalan satırlar çekilir
        let tools = ui
            .ctx()
            .animate_bool(ui.id().with("lyr_tools"), hovered && l.synced);
        let veil = |r: Rect| {
            let under = (r.bottom() - (area.bottom() - 46.0)) / 20.0;
            1.0 - tools * under.clamp(0.0, 1.0)
        };
        let out = sa.show(ui, |ui| {
            ui.set_height(total);
            let origin = ui.max_rect().min;
            for (i, (at, g, small)) in rows.iter().enumerate() {
                let low: f32 = small.iter().map(|(u, _)| u.size().y).sum();
                let whole = Rect::from_min_size(origin + vec2(12.0, *at), vec2(w, g.size().y + low));
                if !ui.is_rect_visible(whole) {
                    continue;
                }
                let r = whole.with_max_y(whole.bottom() - low);
                let beneath = |alpha: &dyn Fn(bool) -> f32| {
                    let mut at = r.left_bottom();
                    for (u, tr) in small {
                        let c = theme::fade(p.text, alpha(*tr));
                        ui.painter().galley_with_override_text_color(at, u.clone(), c);
                        at.y += u.size().y;
                    }
                };
                if !l.synced {
                    ui.painter().galley(r.min, g.clone(), p.text);
                    beneath(&|tr| if tr { 0.75 } else { 0.55 });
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
                let dim = veil(whole) * if free || resp.hovered() { 0.6 } else { dim };
                ui.painter()
                    .galley_with_override_text_color(r.min, g.clone(), theme::fade(p.text, dim));
                beneath(&|tr| under_alpha(tr, cur == Some(i), dim));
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
        self.translate_chip(ui);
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
            self.seek_words(t.id, &st);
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
