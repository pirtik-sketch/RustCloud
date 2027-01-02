//! Rust, app/tube.rs, uygulamanın YouTube Music yarısı — üst çubuktaki geçiş, ana sayfa, Keşfet, arama ve sanatçı
//! sayfaları. Albüm ve listeler, şarkı satırları, sıra ve kitaplık SoundCloud'dakilerle ortaktır.

use super::pages::Act;
use super::quickadd::{drag_sense, DragSrc};
use super::widgets::{self, one_line};
use super::{App, Msg, Page, View};
use crate::icons::{self, Icon};
use crate::local::Artist;
use crate::sc::{Sc, Track};
use crate::theme;
use crate::util::{fmt_count, fmt_time};
use crate::yt::{self, All, Item, Kind, Place, Shelf};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Ana sayfa bu kadar süre yeniden sorulmaz
const HOME_FRESH: Duration = Duration::from_secs(30 * 60);
const ROW: f32 = 58.0;

const KINDS: [Kind; 6] = [
    Kind::All,
    Kind::Songs,
    Kind::Videos,
    Kind::Albums,
    Kind::Artists,
    Kind::Lists,
];

#[derive(Clone, PartialEq)]
pub(super) enum At {
    /// seçili ruh hali düğmesi (boş: hepsi)
    Home(String),
    Explore,
    Search(Kind),
    Artist(String),
    Shelf {
        id: String,
        params: String,
    },
}

/// Açık YouTube Music sayfası
#[derive(Clone)]
pub(super) struct Tube {
    pub(super) at: At,
    data: Option<Rc<yt::Page>>,
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::All => t!("Hepsi", "All"),
        Kind::Songs => t!("Şarkılar", "Songs"),
        Kind::Videos => t!("Videolar", "Videos"),
        Kind::Albums => t!("Albümler", "Albums"),
        Kind::Artists => t!("Sanatçılar", "Artists"),
        Kind::Lists => t!("Çalma listeleri", "Playlists"),
    }
}

fn fetch(sc: &Sc, at: &At, q: &str) -> crate::sc::Res<yt::Page> {
    match at {
        At::Home(params) => sc.yt.home(params),
        At::Explore => sc.yt.explore(),
        At::Search(k) => sc.yt.search(q, *k),
        At::Artist(id) => sc.yt.artist(id),
        At::Shelf { id, params } => sc.yt.shelf(id, params),
    }
}

/// Raftaki şarkılar ve her kartın şarkılar arasındaki yeri
fn songs_of(items: &[Item]) -> (Vec<Track>, Vec<Option<usize>>) {
    let mut list = Vec::new();
    let place = items.iter().map(|i| match i {
        Item::Track(t) => {
            list.push((**t).clone());
            Some(list.len() - 1)
        }
        Item::Entry(_) => None,
    });
    let place = place.collect();
    (list, place)
}

impl App {
    // ---------- gezinme

    fn tube_page_of(at: At) -> Page {
        let mut page = Page::simple(View::Tube);
        // aynı türden iki sayfa birbirinden ayırt edilsin
        page.link = Some(match &at {
            At::Home(p) => format!("home:{p}"),
            At::Explore => "explore".into(),
            At::Search(k) => format!("search:{}", *k as u8),
            At::Artist(id) => Place::Artist(id.clone()).url(),
            At::Shelf { id, params } => Place::Shelf {
                id: id.clone(),
                params: params.clone(),
            }
            .url(),
        });
        page.title = match &at {
            At::Home(_) => "YouTube Music".into(),
            At::Explore => t!("YouTube Music · Keşfet", "YouTube Music · Explore").into(),
            _ => String::new(),
        };
        page.tube = Some(Box::new(Tube { at, data: None }));
        page
    }

    fn open_tube(&mut self, page: Page) {
        self.navigate(page);
        self.load_tube();
    }

    /// Açık YouTube Music sayfasını (yeniden) yükle
    pub(super) fn load_tube(&mut self) {
        let Some(at) = self.page.tube.as_ref().map(|t| t.at.clone()) else {
            return;
        };
        self.search_seq += 1;
        self.searching = true;
        let (seq, sc, q) = (self.search_seq, self.sc.clone(), self.page.search_q.clone());
        self.spawn(move || Msg::Tube {
            seq,
            more: false,
            res: fetch(&sc, &at, &q),
        });
    }

    fn load_tube_more(&mut self) {
        if self.searching {
            return;
        }
        let Some(t) = &self.page.tube else { return };
        let Some(next) = t.data.as_ref().and_then(|d| d.next.clone()) else {
            return;
        };
        let search = matches!(t.at, At::Search(_));
        self.searching = true;
        let (seq, sc) = (self.search_seq, self.sc.clone());
        self.spawn(move || Msg::Tube {
            seq,
            more: true,
            res: match search {
                true => sc.yt.search_more(&next),
                false => sc.yt.more(&next),
            },
        });
    }

    pub(super) fn tube_arrived(&mut self, seq: u64, more: bool, res: crate::sc::Res<yt::Page>) {
        if seq != self.search_seq {
            return;
        }
        self.searching = false;
        let hidden = |t: &Track| self.is_hidden(t);
        let res = res.map(|mut p| {
            for s in &mut p.shelves {
                s.items.retain(|i| !matches!(i, Item::Track(t) if hidden(t)));
            }
            p.shelves.retain(|s| !s.items.is_empty());
            p
        });
        let Some(tube) = self.page.tube.as_mut() else {
            return;
        };
        match res {
            Ok(new) => {
                let new = match tube.data.take().filter(|_| more) {
                    Some(old) => {
                        let mut all = Rc::unwrap_or_clone(old);
                        join(&mut all, new, matches!(tube.at, At::Search(_)));
                        all
                    }
                    None => new,
                };
                if matches!(tube.at, At::Artist(_) | At::Shelf { .. }) && !new.title.is_empty() {
                    self.page.title = new.title.clone();
                }
                let data = Rc::new(new);
                if tube.at == At::Home(String::new()) {
                    self.tube_home = Some((Instant::now(), data.clone()));
                }
                tube.data = Some(data);
            }
            Err(e) => {
                if more {
                    // aynı yeri durmadan yeniden istemesin
                    if let Some(d) = tube.data.as_mut() {
                        Rc::make_mut(d).next = None;
                    }
                }
                self.notify(e, true);
            }
        }
    }

    pub(super) fn open_tube_home(&mut self) {
        let here = |p: &Page| p.tube.as_ref().is_some_and(|t| matches!(t.at, At::Home(_)));
        if here(&self.page) {
            self.close_now();
            self.scroll_to = Some(0.0);
            return;
        }
        let mut page = Self::tube_page_of(At::Home(String::new()));
        let kept = self
            .tube_home
            .as_ref()
            .filter(|(at, _)| at.elapsed() < HOME_FRESH);
        let kept = kept.map(|(_, d)| d.clone());
        let ready = kept.is_some();
        if let Some(t) = &mut page.tube {
            t.data = kept;
        }
        self.navigate(page);
        if !ready {
            self.load_tube();
        }
    }

    pub(super) fn open_tube_explore(&mut self) {
        if self.tube_at() == Some(&At::Explore) {
            self.close_now();
            return;
        }
        self.open_tube(Self::tube_page_of(At::Explore));
    }

    pub(super) fn tube_at(&self) -> Option<&At> {
        self.page.tube.as_ref().map(|t| &t.at)
    }

    pub(super) fn tube_search(&mut self, q: String, kind: Kind) {
        let mut page = Self::tube_page_of(At::Search(kind));
        page.search_q = q;
        self.open_tube(page);
    }

    /// Bir YouTube Music adresini uygulamanın içinde aç
    pub(super) fn open_tube_url(&mut self, url: String, title: String, art: Option<String>) {
        let at = match Place::parse(&url) {
            Some(Place::Artist(id)) => At::Artist(id),
            Some(Place::Shelf { id, params }) => At::Shelf { id, params },
            _ => {
                self.open_link(url, title, art);
                return;
            }
        };
        let mut page = Self::tube_page_of(at);
        page.title = title;
        page.art = art;
        self.open_tube(page);
    }

    /// Üst çubuktaki geçiş; arama sayfasındayken aynı şey öteki yerde aranır
    pub(super) fn set_tube(&mut self, on: bool) {
        if self.settings.tube == on {
            return;
        }
        let searched = match (self.page.view, self.tube_at()) {
            (View::Search, _) | (_, Some(At::Search(_))) => Some(self.page.search_q.clone()),
            _ => None,
        };
        self.settings.tube = on;
        self.save_settings();
        self.suggest.clear();
        self.suggest_q.clear();
        match searched.filter(|q| !q.is_empty()) {
            Some(q) => {
                self.query = q;
                self.submit_search();
            }
            None => {
                self.query.clear();
                self.go_home();
            }
        }
    }

    // ---------- sayfa

    pub(super) fn tube_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let Some(tube) = self.page.tube.as_ref() else {
            return;
        };
        let (at, data) = (tube.at.clone(), tube.data.clone());
        let mut near_end = false;
        let sa = self.page_scroll(("tube", self.back_stack.len()));
        let out = sa.show(ui, |ui| {
            ui.add_space(18.0);
            let mut body = |s: &mut Self, ui: &mut egui::Ui, acts: &mut Vec<Act>| {
                s.tube_top(ui, &at, data.as_deref(), acts);
                if let Some(d) = &data {
                    s.tube_shelves(ui, &at, d, acts);
                }
                s.tube_state(ui, data.as_ref().is_some_and(|d| !d.shelves.is_empty()));
                let (end, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
                near_end = data.is_some() && ui.is_rect_visible(end.expand(700.0));
            };
            body(self, ui, acts);
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
        if near_end {
            self.load_tube_more();
        }
    }

    fn tube_state(&mut self, ui: &mut egui::Ui, filled: bool) {
        let p = theme::p();
        if self.searching {
            ui.add_space(14.0);
            ui.vertical_centered(|ui| ui.spinner());
        } else if !filled {
            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                let text = match self.tube_at() {
                    Some(At::Search(_)) => t!("Sonuç bulunamadı.", "No results."),
                    _ => t!(
                        "YouTube Music'ten bir şey gelmedi.",
                        "Nothing came from YouTube Music."
                    ),
                };
                ui.label(RichText::new(text).size(15.0).color(p.secondary));
                ui.add_space(8.0);
                if widgets::pill(ui, t!("Yeniden dene", "Try again"), false).clicked() {
                    self.load_tube();
                }
            });
        }
    }

    /// Sayfanın başı: selam ve düğmeler, arama türleri ya da sanatçı bandı
    fn tube_top(&mut self, ui: &mut egui::Ui, at: &At, data: Option<&yt::Page>, acts: &mut Vec<Act>) {
        let p = theme::p();
        let big = |ui: &mut egui::Ui, text: &str| {
            ui.label(RichText::new(text).font(theme::bold(28.0)).color(p.text));
        };
        match at {
            At::Home(now) => {
                big(ui, "YouTube Music");
                ui.add_space(8.0);
                let mut go = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for c in data.map_or(&[][..], |d| &d.chips) {
                        if widgets::chip(ui, &c.title, c.on).clicked() {
                            go = Some(if c.on { String::new() } else { c.params.clone() });
                        }
                    }
                });
                if let Some(params) = go.filter(|g| g != now) {
                    self.open_tube(Self::tube_page_of(At::Home(params)));
                }
                ui.add_space(24.0);
            }
            At::Explore => {
                big(ui, t!("Keşfet", "Explore"));
                ui.add_space(18.0);
            }
            At::Search(now) => {
                let q = &self.page.search_q;
                big(ui, &tf!("“{}” için sonuçlar", "Results for “{}”", q));
                ui.add_space(10.0);
                let mut go = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for k in KINDS {
                        if widgets::chip(ui, kind_name(k), k == *now).clicked() && k != *now {
                            go = Some(k);
                        }
                    }
                });
                if let Some(k) = go {
                    let q = self.page.search_q.clone();
                    self.tube_search(q, k);
                }
                ui.add_space(20.0);
            }
            At::Artist(id) => self.tube_artist(ui, id, data, acts),
            At::Shelf { .. } => {
                big(ui, &self.page.title);
                ui.add_space(18.0);
            }
        }
    }

    /// Sanatçının afişi: geniş fotoğraf, üstünde adı; altında düğmeler
    fn tube_artist(&mut self, ui: &mut egui::Ui, id: &str, data: Option<&yt::Page>, acts: &mut Vec<Act>) {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, (w * 0.27).clamp(210.0, 340.0)), Sense::hover());
        let raw = data.and_then(|d| d.art.clone()).or_else(|| self.page.art.clone());
        let seed = yt::key(id);
        let rad = theme::r(0.0, 16.0);
        let tint = theme::darken(widgets::placeholder(seed), 0.6);
        ui.painter().rect_filled(r, rad, tint);
        let wide = raw.as_deref().map(|a| yt::sized_to(a, 1400, 560));
        if let Some((tex, size)) = wide.and_then(|u| self.art_tex_sized(&u)) {
            let uv = middle(size, r.size());
            egui::Image::new((tex, r.size()))
                .uv(uv)
                .rounding(rad)
                .paint_at(ui, r);
        }
        widgets::shaded(ui.painter(), r, rad, |_, y| {
            Color32::from_black_alpha((((y - 0.3).max(0.0) / 0.7).powf(1.2) * 215.0) as u8)
        });
        let title = self.page.title.clone();
        let sub = data.map(|d| d.sub.clone()).unwrap_or_default();
        let soft = Color32::from_white_alpha(205);
        let size = theme::r(34.0, 44.0);
        let g = one_line(ui, &title, theme::bold(size), Color32::WHITE, w - 48.0);
        let y = r.bottom() - 50.0 - g.size().y;
        ui.painter().galley(pos2(r.left() + 24.0, y), g, Color32::WHITE);
        let g = one_line(ui, &sub, theme::regular(14.0), soft, w - 48.0);
        ui.painter()
            .galley(pos2(r.left() + 24.0, r.bottom() - 42.0), g, soft);

        let rows = data.and_then(|d| d.shelves.iter().find(|s| s.rows).or(d.shelves.first()));
        let songs = rows.map(|s| songs_of(&s.items).0).unwrap_or_default();
        ui.add_space(14.0);
        widgets::hrow(ui, 36.0, |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if !songs.is_empty() {
                if icon_pill(ui, Icon::Play, t!("Oynat", "Play"), true).clicked() {
                    acts.push(Act::PlayList(songs.clone(), 0));
                }
                if icon_pill(ui, Icon::Shuffle, t!("Karıştır", "Shuffle"), false).clicked() {
                    self.set_shuffle(true);
                    let k = crate::util::next_rand(&mut self.rng) % songs.len() as u64;
                    acts.push(Act::PlayList(songs.clone(), k as usize));
                }
                if icon_pill(ui, Icon::Radio, t!("Radyo", "Radio"), false).clicked() {
                    acts.push(Act::Radio(songs[0].clone()));
                }
            }
            let a = Artist {
                id: seed,
                name: title,
                avatar: raw.as_deref().map(|a| yt::sized(a, 300)),
                url: self.page.link.clone(),
            };
            let on = self.is_following(a.id);
            let (icon, text) = match on {
                true => (Icon::Check, t!("Takiptesin", "Following")),
                false => (Icon::Person, t!("Takip et", "Follow")),
            };
            if data.is_some() && icon_pill(ui, icon, text, false).clicked() {
                acts.push(Act::Follow(a));
            }
            if let Some(u) = self.page.link.clone() {
                if icons::button(ui, Icon::Link, 34.0, false)
                    .on_hover_text(t!("Bağlantıyı kopyala", "Copy link"))
                    .clicked()
                {
                    acts.push(Act::Copy(u.clone()));
                }
                if icons::button(ui, Icon::Share, 34.0, false)
                    .on_hover_text(t!("YouTube Music'te aç", "Open on YouTube Music"))
                    .clicked()
                {
                    acts.push(Act::Url(u));
                }
            }
        });
        ui.add_space(24.0);
    }

    /// Albüm ve liste sayfasının başı: solda kapak, yanında ad ve oynat
    pub(super) fn tube_banner(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let first = self.page.tracks.first().cloned();
        let url = self
            .page
            .art
            .clone()
            .or_else(|| first.as_ref().and_then(|t| t.art_url("t500x500")));
        let seed = yt::key(&self.page.title);
        let side = r.height() - 32.0;
        let art = Rect::from_min_size(pos2(r.left(), r.top() + 8.0), vec2(side, side));
        if !p.classic {
            widgets::shadow(ui.painter(), art, 14.0, 34.0, 120);
        }
        let tex = url.as_deref().and_then(|u| self.art_tex(u));
        widgets::art(ui, art, tex, seed, 0.0, false);
        let x = art.right() + 32.0;
        let w = (r.right() - x).max(80.0);
        let list = self.page.link.as_deref().is_some_and(|l| l.contains("list="));
        let kind = match list {
            true => t!("Çalma listesi", "Playlist"),
            false => t!("Albüm", "Album"),
        };
        let mut y = art.top() + 26.0;
        ui.painter()
            .text(pos2(x, y), Align2::LEFT_TOP, kind, theme::bold(13.0), p.secondary);
        y += 24.0;
        let mut size = 38.0;
        let title = self.page.title.clone();
        let mut g = one_line(ui, &title, theme::bold(size), p.text, w);
        while g.elided && size > 22.0 {
            size -= 2.0;
            g = one_line(ui, &title, theme::bold(size), p.text, w);
        }
        let tall = g.size().y;
        ui.painter().galley(pos2(x, y), g, p.text);
        y += tall + 8.0;
        let n = self.page.tracks.len();
        let ms: u64 = self.page.tracks.iter().map(Track::duration_ms).sum();
        if n > 0 {
            let time = super::listpage::long_duration(ms);
            let mut line = tf!("{} şarkı · {}", "{} songs · {}", n, time);
            if let Some(t) = first.as_ref().filter(|_| !list) {
                line = format!("{} · {line}", t.artist());
            }
            let g = one_line(ui, &line, theme::regular(14.0), p.secondary, w);
            ui.painter().galley(pos2(x, y), g, p.secondary);
        }
        let at = Rect::from_min_size(pos2(x, art.bottom() - 62.0), vec2(w, 40.0));
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let mut line = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(layout));
        line.spacing_mut().item_spacing.x = 10.0;
        if n == 0 {
            return;
        }
        let on = self.queue_is_page() && self.is_playing();
        let (icon, text) = match on {
            true => (Icon::Pause, t!("Duraklat", "Pause")),
            false => (Icon::Play, t!("Oynat", "Play")),
        };
        if icon_pill(&mut line, icon, text, true).clicked() {
            self.play_page_all();
        }
        if let Some(t) = first {
            if icon_pill(&mut line, Icon::Radio, t!("Radyo", "Radio"), false).clicked() {
                self.start_radio(t);
            }
        }
    }

    fn tube_shelves(&mut self, ui: &mut egui::Ui, at: &At, data: &yt::Page, acts: &mut Vec<Act>) {
        let single = matches!(at, At::Search(k) if *k != Kind::All) || matches!(at, At::Shelf { .. });
        let whole = single && data.shelves.len() == 1;
        let mut shelves = data.shelves.iter().enumerate();
        if *at == At::Search(Kind::All) {
            // en iyi sonuç ilk şarkıların yanında durur
            let songs = data.shelves.first().filter(|s| s.rows);
            let top = data.top.as_ref().or(songs.and_then(|s| s.items.first()));
            if let (Some(top), Some(s)) = (top, songs) {
                shelves.next();
                self.tube_best(ui, top, s, acts);
            }
        }
        for (k, s) in shelves {
            let list = whole || matches!(at, At::Artist(_)) && s.rows;
            self.tube_shelf(ui, k, s, list, acts);
        }
        if *at == At::Explore && !data.chips.is_empty() {
            self.section_head(ui, t!("Ruh halleri ve türler", "Moods and genres"), None);
            self.tube_moods(ui, &data.chips);
        }
        if matches!(at, At::Artist(_)) && !data.about.is_empty() {
            self.section_head(ui, t!("Hakkında", "About"), None);
            let c = theme::p().secondary;
            ui.add(egui::Label::new(RichText::new(&data.about).size(13.5).color(c)).wrap());
        }
    }

    fn open_all(&mut self, s: &Shelf) {
        match &s.all {
            Some(All::Page(u)) => self.open_tube_url(u.clone(), s.title.clone(), None),
            Some(All::Found(kind)) => {
                let q = self.page.search_q.clone();
                self.tube_search(q, *kind);
            }
            None => {}
        }
    }

    /// Aramada: solda en iyi sonucun büyük kartı, sağda ilk şarkılar
    fn tube_best(&mut self, ui: &mut egui::Ui, top: &Item, songs: &Shelf, acts: &mut Vec<Act>) {
        let p = theme::p();
        let w = ui.available_width();
        let (list, _) = songs_of(&songs.items);
        let n = list.len().min(4);
        let side = (w * 0.3).clamp(260.0, 400.0);
        let wide = w > 760.0;
        let h = 4.0 * ROW;
        let card = |s: &mut Self, ui: &mut egui::Ui, w: f32, acts: &mut Vec<Act>| {
            s.section_head(ui, t!("En iyi sonuç", "Top result"), None);
            let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
            let fill = if resp.hovered() { p.surface_hi } else { p.card };
            ui.painter().rect_filled(r, theme::r(2.0, 14.0), fill);
            let (title, sub, art, round) = match top {
                Item::Track(t) => {
                    let what = if yt::is_clip(t) {
                        "Video"
                    } else {
                        t!("Şarkı", "Song")
                    };
                    let sub = format!("{what} · {}", t.artist());
                    (t.title().to_owned(), sub, t.art_url("t300x300"), false)
                }
                Item::Entry(e) => {
                    let round = matches!(e.kind, crate::sc::EntryKind::User(_));
                    (e.title.clone(), e.subtitle.clone(), e.art_url.clone(), round)
                }
            };
            let pic = Rect::from_min_size(r.min + vec2(18.0, 18.0), vec2(104.0, 104.0));
            let tex = art.as_deref().and_then(|u| s.art_tex(u));
            widgets::art(ui, pic, tex, yt::key(&title), 0.0, round);
            let room = r.width() - 36.0;
            let g = one_line(ui, &title, theme::bold(24.0), p.text, room);
            ui.painter()
                .galley(pos2(r.left() + 18.0, pic.bottom() + 16.0), g, p.text);
            let g = one_line(ui, &sub, theme::regular(13.0), p.secondary, room - 60.0);
            ui.painter()
                .galley(pos2(r.left() + 18.0, pic.bottom() + 48.0), g, p.secondary);
            let c = r.right_bottom() - vec2(40.0, 40.0);
            let b = Rect::from_center_size(c, vec2(48.0, 48.0));
            let play = ui.interact(b, ui.id().with("best_play"), Sense::click());
            ui.painter()
                .circle_filled(c, if play.hovered() { 25.0 } else { 23.0 }, p.accent);
            let tri = Rect::from_center_size(c + vec2(1.5, 0.0), vec2(15.0, 17.0));
            icons::paint(ui.painter(), Icon::Play, tri, p.on_accent);
            let hit = egui::CursorIcon::PointingHand;
            let (play, resp) = (play.on_hover_cursor(hit), resp.on_hover_cursor(hit));
            match top {
                Item::Track(t) => {
                    resp.context_menu(|ui| s.track_menu(ui, t, None, acts));
                    if play.clicked() || resp.clicked() {
                        acts.push(Act::PlayList(vec![(**t).clone()], 0));
                    }
                }
                // sanatçıda ilk şarkılar onunkilerdir
                Item::Entry(_) if play.clicked() => acts.push(Act::PlayList(list.clone(), 0)),
                Item::Entry(e) if resp.clicked() => acts.push(Act::OpenEntry(e.clone())),
                Item::Entry(_) => {}
            }
        };
        if !wide {
            card(self, ui, w, acts);
            ui.add_space(24.0);
        }
        let mut all = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if wide {
                ui.vertical(|ui| {
                    ui.set_width(side);
                    card(self, ui, side, acts);
                });
                ui.add_space(28.0);
            }
            ui.vertical(|ui| {
                all = self.section_head(ui, &songs.title, Some(t!("Tümünü gör", "View all")));
                self.song_rows(ui, "best", &list, n, acts);
            });
        });
        if all {
            self.open_all(songs);
        }
        ui.add_space(26.0);
    }

    /// `whole`: rafın tamamı aşağı doğru; değilse yana kayan raf
    fn tube_shelf(&mut self, ui: &mut egui::Ui, k: usize, s: &Shelf, whole: bool, acts: &mut Vec<Act>) {
        let (songs, place) = songs_of(&s.items);
        let rows = s.rows && songs.len() == s.items.len();
        let w = ui.available_width();
        let card = vec2(super::home::CARD, super::home::CARD + 50.0);
        if whole {
            if !s.title.is_empty() {
                let all = s.all.as_ref().map(|_| t!("Tümünü gör", "View all"));
                if self.section_head(ui, &s.title, all) {
                    self.open_all(s);
                }
            }
            if rows {
                self.song_rows(ui, k, &songs, songs.len(), acts);
                ui.add_space(26.0);
                return;
            }
            let gap = 18.0;
            let cols = ((w + gap) / (card.x + gap)).floor().max(1.0) as usize;
            let step = (w - gap * (cols as f32 - 1.0)) / cols as f32;
            let side = step.min(card.x * 1.2);
            for row in 0..s.items.len().div_ceil(cols) {
                let (line, _) = ui.allocate_exact_size(vec2(w, side + 64.0), Sense::hover());
                if !ui.is_rect_visible(line) {
                    continue;
                }
                for c in 0..cols.min(s.items.len() - row * cols) {
                    let min = line.min + vec2(c as f32 * (step + gap), 0.0);
                    let r = Rect::from_min_size(min, vec2(side, side + 50.0));
                    self.tube_card(ui, r, s, &songs, &place, row * cols + c, acts);
                }
            }
            return;
        }
        if rows {
            // dörder şarkılık sütunlar
            let cols = ((w / 330.0) as usize).clamp(1, 4);
            let cell = vec2(w / cols as f32 - 14.0, 4.0 * ROW);
            let n = songs.len().div_ceil(4);
            if self.strip(ui, k, s, cell, 14.0, n, |me, ui, r, c| {
                for i in (c * 4)..((c + 1) * 4).min(songs.len()) {
                    let at = r.min + vec2(0.0, (i % 4) as f32 * ROW);
                    let row = Rect::from_min_size(at, vec2(r.width(), ROW));
                    me.song_row(ui, row, &songs, i, acts);
                }
            }) {
                self.open_all(s);
            }
            return;
        }
        if self.strip(ui, k, s, card, 18.0, s.items.len(), |me, ui, r, i| {
            me.tube_card(ui, r, s, &songs, &place, i, acts)
        }) {
            self.open_all(s);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tube_card(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        s: &Shelf,
        songs: &[Track],
        place: &[Option<usize>],
        i: usize,
        acts: &mut Vec<Act>,
    ) {
        match (&s.items[i], place[i]) {
            (Item::Track(_), Some(at)) => self.track_card(ui, r, songs, at, acts),
            (Item::Entry(e), _) => self.entry_card(ui, r, e, acts),
            _ => {}
        }
    }

    /// Başlığı ve sağ üstünde okları olan, yana kayan raf; "tümü"ne basıldıysa true
    #[allow(clippy::too_many_arguments)]
    fn strip(
        &mut self,
        ui: &mut egui::Ui,
        k: usize,
        s: &Shelf,
        cell: egui::Vec2,
        gap: f32,
        n: usize,
        mut draw: impl FnMut(&mut Self, &mut egui::Ui, Rect, usize),
    ) -> bool {
        let p = theme::p();
        let w = ui.available_width();
        let sid = ui.id().with(("tube_strip", k));
        let over = if s.over.is_empty() { 0.0 } else { 18.0 };
        let (h, _) = ui.allocate_exact_size(vec2(w, 32.0 + over), Sense::hover());
        if over > 0.0 {
            let c = p.secondary;
            let g = one_line(ui, &s.over, theme::bold(11.5), c, w - 190.0);
            ui.painter().galley(h.min, g, c);
        }
        let g = one_line(ui, &s.title, theme::bold(22.0), p.text, w - 190.0);
        let mid = h.bottom() - 16.0;
        ui.painter()
            .galley(pos2(h.left(), mid - g.size().y / 2.0), g, p.text);
        // oklar geçen karede ölçülen yere göre yanar
        let (off, max): (f32, f32) = ui.data(|d| d.get_temp(sid)).unwrap_or((0.0, 0.0));
        let mut x = h.right() - 16.0;
        let mut jump = None;
        for (icon, dir, on) in [
            (Icon::Forward, 1.0, off < max - 1.0),
            (Icon::Back, -1.0, off > 1.0),
        ] {
            if max <= 1.0 {
                break;
            }
            let b = Rect::from_center_size(pos2(x, mid), vec2(30.0, 30.0));
            x -= 34.0;
            let c = if on { p.text } else { p.faint };
            let id = sid.with(dir as i32);
            if widgets::hit_icon(ui, b, id, icon, c, if on { p.accent } else { c }).clicked() && on {
                jump = Some((off + dir * w * 0.85).clamp(0.0, max));
            }
        }
        let mut all = false;
        if s.all.is_some() {
            let text = t!("Tümünü gör", "View all");
            let g = ui
                .painter()
                .layout_no_wrap(text.to_owned(), theme::bold(12.5), p.secondary);
            let b =
                Rect::from_center_size(pos2(x + 8.0 - g.size().x / 2.0, mid), g.size() + vec2(20.0, 12.0));
            let resp = ui
                .interact(b, sid.with("all"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let c = if resp.hovered() { p.text } else { p.secondary };
            ui.painter()
                .galley_with_override_text_color(b.center() - g.size() / 2.0, g, c);
            all = resp.clicked();
        }
        ui.add_space(10.0);
        let mut sa = egui::ScrollArea::horizontal()
            .id_salt(sid)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, true]);
        if let Some(to) = jump {
            sa = sa.horizontal_scroll_offset(to);
        }
        let out = sa.show(ui, |ui| {
            ui.push_id(sid, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for i in 0..n {
                        let (r, _) = ui.allocate_exact_size(cell, Sense::hover());
                        if ui.is_rect_visible(r) {
                            draw(self, ui, r, i);
                        }
                    }
                });
            });
        });
        let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
        let now = (out.state.offset.x, max);
        if now != (off, max) || jump.is_some() {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(sid, now));
        ui.add_space(26.0);
        all
    }

    fn tube_moods(&mut self, ui: &mut egui::Ui, moods: &[yt::Chip]) {
        let p = theme::p();
        let (w, gap) = (ui.available_width(), 12.0);
        let cols = ((w + gap) / (190.0 + gap)).floor().max(2.0) as usize;
        let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let rows = moods.len().div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (48.0 + gap)), Sense::hover());
        for (i, m) in moods.iter().enumerate() {
            let at = vec2((i % cols) as f32 * (cw + gap), (i / cols) as f32 * (48.0 + gap));
            let r = Rect::from_min_size(area.min + at, vec2(cw, 48.0));
            if !ui.is_rect_visible(r) {
                continue;
            }
            let resp = ui
                .interact(r, ui.id().with(("tube_mood", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let rad = theme::r(2.0, 10.0);
            let fill = if resp.hovered() { p.surface_hi } else { p.card };
            ui.painter().rect_filled(r, rad, fill);
            let [_, red, green, blue] = m.color.to_be_bytes();
            let stripe = Rect::from_min_size(r.min + vec2(8.0, 12.0), vec2(4.0, 24.0));
            ui.painter()
                .rect_filled(stripe, 2.0, Color32::from_rgb(red, green, blue));
            let g = one_line(ui, &m.title, theme::bold(14.0), p.text, cw - 34.0);
            ui.painter()
                .galley(pos2(r.left() + 22.0, r.center().y - g.size().y / 2.0), g, p.text);
            if resp.clicked() {
                let at = At::Shelf {
                    id: "FEmusic_moods_and_genres_category".into(),
                    params: m.params.clone(),
                };
                let mut page = Self::tube_page_of(at);
                page.title = m.title.clone();
                self.open_tube(page);
            }
        }
    }

    /// Alt alta şarkı satırları
    fn song_rows(
        &mut self,
        ui: &mut egui::Ui,
        salt: impl std::hash::Hash,
        list: &[Track],
        n: usize,
        acts: &mut Vec<Act>,
    ) {
        ui.push_id(salt, |ui| {
            let w = ui.available_width();
            let (area, _) = ui.allocate_exact_size(vec2(w, n as f32 * ROW), Sense::hover());
            for i in 0..n {
                let at = area.min + vec2(0.0, i as f32 * ROW);
                let r = Rect::from_min_size(at, vec2(w, ROW));
                if ui.is_rect_visible(r) {
                    self.song_row(ui, r, list, i, acts);
                }
            }
        });
    }

    /// Kapak, ad, sanatçı; genişse albüm, dinlenme ve süre sütunları; sağda menüsü
    fn song_row(&mut self, ui: &mut egui::Ui, r: Rect, list: &[Track], i: usize, acts: &mut Vec<Act>) {
        let p = theme::p();
        let t = &list[i];
        let resp = ui.interact(r, ui.id().with(("row", t.id, i)), drag_sense(ui));
        self.drag_source(&resp, t, DragSrc::Other);
        let hov = ui.rect_contains_pointer(r) && self.drag.is_none();
        let is_cur = self.is_current(t);
        let back = r.shrink2(vec2(0.0, 1.0));
        if hov || is_cur {
            let c = if hov { p.surface } else { p.card };
            ui.painter().rect_filled(back, theme::r(2.0, 10.0), c);
        }
        let cy = r.center().y;
        let art = Rect::from_center_size(pos2(r.left() + 30.0, cy), vec2(42.0, 42.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 0.0, false);
        if hov || is_cur {
            let rad = widgets::art_radius(art, 0.0);
            ui.painter().rect_filled(art, rad, Color32::from_black_alpha(120));
            let small = Rect::from_center_size(art.center(), vec2(13.0, 14.0));
            if is_cur && self.is_playing() && !hov {
                let time = ui.input(|i| i.time);
                widgets::eq_bars(ui.painter(), small, time, p.accent, true);
            } else {
                let playing = is_cur && self.is_playing();
                let icon = if playing { Icon::Pause } else { Icon::Play };
                icons::paint(ui.painter(), icon, small, Color32::WHITE);
            }
        }
        let wide = r.width() > 620.0;
        let mut right = r.right() - 12.0;
        let dots = Rect::from_center_size(pos2(right - 12.0, cy), vec2(28.0, 28.0));
        right = dots.left() - 8.0;
        if wide {
            let time = t.duration_ms();
            if time > 0 {
                let at = pos2(right, cy);
                let c = p.secondary;
                ui.painter()
                    .text(at, Align2::RIGHT_CENTER, fmt_time(time), theme::regular(12.5), c);
            }
            right -= 58.0;
        }
        let plus = Rect::from_center_size(pos2(right - 14.0, cy), vec2(28.0, 28.0));
        let heart = plus.translate(vec2(-30.0, 0.0));
        let (has, liked) = (self.in_lists.contains(&t.id), self.is_liked(t.id));
        if wide || hov || has {
            right -= if wide { 64.0 } else { 32.0 };
        }
        let x = art.right() + 14.0;
        let mut tw = right - x;
        let plays = t
            .playback_count
            .map(|n| tf!("{} dinlenme", "{} plays", fmt_count(n)));
        if wide {
            // dinlenme kendi kadar yer, albüm kalanın üçte birini alır
            let (album, count) = ((tw * 0.28).min(280.0), 124.0);
            let cols = [
                (right - count - album, album, t.album().to_owned()),
                (right - count, count, plays.clone().unwrap_or_default()),
            ];
            for (x, w, text) in cols {
                let g = one_line(ui, &text, theme::regular(13.0), p.secondary, w - 14.0);
                ui.painter()
                    .galley(pos2(x, cy - g.size().y / 2.0), g, p.secondary);
            }
            tw -= album + count + 10.0;
        }
        let c = match (is_cur, self.can_play(t)) {
            (true, _) => p.accent,
            (_, true) => p.text,
            _ => p.faint,
        };
        let mut tx = x;
        if t.is_explicit() {
            tx += widgets::explicit_badge(ui.painter(), pos2(tx, cy - 9.0));
        }
        let at = pos2(tx, cy - 18.0);
        widgets::sliding(ui, at, t.title(), theme::bold(14.0), c, tw - (tx - x), hov);
        let who = one_line(ui, t.artist(), theme::regular(12.5), p.secondary, tw);
        let ar = Rect::from_min_size(pos2(x, cy + 2.0), who.size());
        let a = ui
            .interact(ar, ui.id().with(("row_artist", t.id, i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let ac = if a.hovered() { p.text } else { p.secondary };
        ui.painter().galley_with_override_text_color(ar.min, who, ac);
        let mut rest: Vec<String> = t.note().map(str::to_owned).into_iter().collect();
        rest.extend(plays.filter(|_| !wide));
        let left = tw - ar.width();
        if !rest.is_empty() && left > 40.0 {
            let text = format!(" · {}", rest.join(" · "));
            let g = one_line(ui, &text, theme::regular(12.5), p.secondary, left);
            ui.painter().galley(ar.right_top(), g, p.secondary);
        }
        if hov || has {
            self.add_button(ui, plus, t, ui.id().with(("row_add", t.id, i)), false);
        }
        if wide && (hov || liked) {
            let icon = if liked { Icon::Heart } else { Icon::HeartLine };
            let c = if liked { p.accent } else { p.text };
            let id = ui.id().with(("row_like", t.id, i));
            if widgets::hit_icon(ui, heart, id, icon, c, p.accent)
                .on_hover_text(super::pages::like_tip(liked))
                .clicked()
            {
                acts.push(Act::Like(t.clone()));
            }
        }
        let id = ui.id().with(("row_more", t.id, i));
        let c = if hov { p.text } else { p.secondary };
        let more = widgets::hit_icon(ui, dots, id, Icon::More, c, p.accent);
        let popup = id.with("menu");
        if more.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let close = egui::PopupCloseBehavior::CloseOnClick;
        egui::popup_below_widget(ui, popup, &more, close, |ui| self.track_menu(ui, t, None, acts));
        resp.context_menu(|ui| self.track_menu(ui, t, None, acts));
        if a.clicked() {
            acts.push(Act::Artist(t.clone()));
        } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::PlayList(list.to_vec(), i));
        }
    }

    // ---------- üst çubuk

    /// SoundCloud | YouTube Music; `short`: yalnızca simgeler
    pub(super) fn tube_switch(&mut self, ui: &mut egui::Ui, short: bool) {
        let p = theme::p();
        let on = self.settings.tube;
        let widths = switch_widths(ui, short);
        let total: f32 = widths.iter().sum::<f32>() + 6.0;
        let (r, _) = ui.allocate_exact_size(vec2(total, 30.0), Sense::hover());
        let rad = theme::r(4.0, 15.0);
        ui.painter().rect_filled(r, rad, p.header_field);
        let mut x = r.left() + 3.0;
        for (i, w) in widths.iter().enumerate() {
            let b = Rect::from_min_size(pos2(x, r.top() + 3.0), vec2(*w, 24.0));
            x += w;
            let sel = on == (i == 1);
            let resp = ui
                .interact(b, ui.id().with(("service", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if sel {
                ui.painter().rect_filled(b, theme::r(3.0, 12.0), p.accent);
            }
            let c = match (sel, resp.hovered()) {
                (true, _) => p.on_accent,
                (false, true) => p.text,
                _ => p.secondary,
            };
            let at = pos2(b.left() + 17.0, b.center().y);
            let back = if sel {
                p.accent
            } else {
                theme::over(p.bg, p.header)
            };
            mark(ui.painter(), i == 1, at, c, back);
            if !short {
                let at = pos2(b.left() + 31.0, b.center().y);
                ui.painter()
                    .text(at, Align2::LEFT_CENTER, SHORT[i], theme::bold(12.5), c);
            }
            if resp.on_hover_text(SERVICES[i]).clicked() {
                self.set_tube(i == 1);
            }
        }
    }
}

pub(super) const SERVICES: [&str; 2] = ["SoundCloud", "YouTube Music"];

/// Düğmedeki kısa adları
const SHORT: [&str; 2] = ["SoundCloud", "YouTube"];

fn switch_widths(ui: &egui::Ui, short: bool) -> [f32; 2] {
    SHORT.map(|s| {
        let text = || {
            let g = ui
                .painter()
                .layout_no_wrap(s.to_owned(), theme::bold(12.5), Color32::WHITE);
            g.size().x
        };
        if short {
            34.0
        } else {
            text() + 43.0
        }
    })
}

/// Geçiş düğmesinin genişliği, sağındaki boşlukla
pub(super) fn switch_width(ui: &egui::Ui, short: bool) -> f32 {
    switch_widths(ui, short).iter().sum::<f32>() + 6.0 + 12.0
}

/// Ses çubukları ya da oynat işaretli daire
fn mark(p: &egui::Painter, tube: bool, c: egui::Pos2, color: Color32, back: Color32) {
    if tube {
        p.circle_filled(c, 7.0, color);
        let tri = Rect::from_center_size(c + vec2(0.7, 0.0), vec2(5.5, 6.5));
        icons::paint(p, Icon::Play, tri, back);
        return;
    }
    for (i, h) in [5.0f32, 9.0, 13.0, 8.0].iter().enumerate() {
        let x = c.x - 7.0 + i as f32 * 4.0;
        let bar = Rect::from_center_size(pos2(x + 1.0, c.y), vec2(2.4, *h));
        p.rect_filled(bar, 1.0, color);
    }
}

/// Simgeli yuvarlak düğme; `main`: sayfanın asıl işi
fn icon_pill(ui: &mut egui::Ui, icon: Icon, text: &str, main: bool) -> egui::Response {
    let p = theme::p();
    let c = if main { p.on_accent } else { p.text };
    let g = ui.painter().layout_no_wrap(text.to_owned(), theme::bold(13.5), c);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 50.0, 36.0), Sense::click());
    let fill = match (main, resp.hovered()) {
        (true, false) => p.accent,
        (true, true) => theme::mix(p.accent, p.text, 0.15),
        (false, true) => p.surface_hi,
        (false, false) => p.surface,
    };
    ui.painter().rect_filled(r, theme::r(4.0, 18.0), fill);
    let at = Rect::from_center_size(pos2(r.left() + 22.0, r.center().y), vec2(13.0, 13.0));
    icons::paint(ui.painter(), icon, at, c);
    ui.painter()
        .galley(pos2(r.left() + 36.0, r.center().y - g.size().y / 2.0), g, c);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Resmin, kutuyu boşluksuz dolduran orta parçası
fn middle(pic: egui::Vec2, frame: egui::Vec2) -> Rect {
    let k = (frame.x / pic.x.max(1.0)).max(frame.y / pic.y.max(1.0));
    let part = (frame / (pic * k).max(vec2(1.0, 1.0))).min(vec2(1.0, 1.0));
    Rect::from_center_size(pos2(0.5, 0.5), part)
}

/// Sayfanın devamını ekle; aramada satırlar tek rafta toplanır
fn join(all: &mut yt::Page, new: yt::Page, search: bool) {
    all.next = new.next;
    match all.shelves.last_mut().filter(|_| search) {
        Some(last) => last.items.extend(new.shelves.into_iter().flat_map(|s| s.items)),
        None => all.shelves.extend(new.shelves),
    }
}
