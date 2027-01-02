//! Rust, app/tube.rs, uygulamanın YouTube Music yarısı — üst çubuktaki geçiş, ana sayfa, Keşfet, arama ve sanatçı
//! sayfaları. Albüm ve listeler, şarkı satırları, sıra ve kitaplık SoundCloud'dakilerle ortaktır.

use super::pages::{small_btn, Act};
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
            ui.add_space(28.0);
            let mut body = |s: &mut Self, ui: &mut egui::Ui, acts: &mut Vec<Act>| {
                s.tube_top(ui, &at, data.as_deref(), acts);
                if let Some(d) = &data {
                    s.tube_shelves(ui, &at, d, acts);
                }
                s.tube_state(ui, data.as_ref().is_some_and(|d| !d.shelves.is_empty()));
                let (end, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
                near_end = data.is_some() && ui.is_rect_visible(end.expand(700.0));
            };
            if matches!(at, At::Home(_)) {
                self.two_columns(ui, acts, |s, ui, acts| body(s, ui, acts));
            } else {
                body(self, ui, acts);
            }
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
                widgets::hrow(ui, 38.0, |ui| {
                    big(ui, "YouTube Music");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.searching {
                            ui.spinner();
                        } else if icons::button(ui, Icon::Refresh, 32.0, false)
                            .on_hover_text(t!("Yenile (F5)", "Refresh (F5)"))
                            .clicked()
                        {
                            self.load_tube();
                        }
                    });
                });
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

    /// Sanatçının bandı: fotoğraf, ad, dinleyici ve düğmeler
    fn tube_artist(&mut self, ui: &mut egui::Ui, id: &str, data: Option<&yt::Page>, acts: &mut Vec<Act>) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 240.0), Sense::hover());
        let raw = data.and_then(|d| d.art.clone()).or_else(|| self.page.art.clone());
        let url = raw.map(|a| yt::sized(&a, 400));
        let url_entry = yt::key(id);
        let tint = url
            .as_deref()
            .and_then(|u| self.art_tint(u))
            .filter(|_| self.settings.art_color)
            .unwrap_or_else(|| widgets::placeholder(url_entry));
        widgets::dgradient(
            ui.painter(),
            r,
            theme::darken(tint, 0.85),
            theme::darken(tint, 0.35),
        );
        let side = r.height() - 48.0;
        let art = Rect::from_min_size(r.min + vec2(24.0, 24.0), vec2(side, side));
        widgets::shadow(ui.painter(), art, side / 2.0, 30.0, 110);
        let tex = url.as_deref().and_then(|u| self.art_tex(u));
        widgets::art(ui, art, tex, url_entry, 0.0, true);
        let x = art.right() + 28.0;
        let w = (r.right() - x - 24.0).max(80.0);
        let title = self.page.title.clone();
        let g = one_line(ui, &title, theme::bold(32.0), Color32::WHITE, w);
        ui.painter().galley(pos2(x, r.top() + 44.0), g, Color32::WHITE);
        let soft = Color32::from_white_alpha(200);
        let sub = data.map(|d| d.sub.clone()).unwrap_or_default();
        let g = one_line(ui, &sub, theme::regular(14.0), soft, w);
        ui.painter().galley(pos2(x, r.top() + 90.0), g, soft);
        let songs = data.map(|d| {
            let rows = d.shelves.iter().find(|s| s.rows).or(d.shelves.first());
            rows.map(|s| songs_of(&s.items).0).unwrap_or_default()
        });
        let songs = songs.unwrap_or_default();
        let y = r.top() + 132.0;
        if !songs.is_empty() {
            let c = pos2(x + 26.0, y + 26.0);
            let b = Rect::from_center_size(c, vec2(52.0, 52.0));
            let resp = ui.interact(b, ui.id().with("tube_play"), Sense::click());
            let p = theme::p();
            ui.painter()
                .circle_filled(c, if resp.hovered() { 27.0 } else { 26.0 }, p.accent);
            let tri = Rect::from_center_size(c + vec2(2.0, 0.0), vec2(17.0, 20.0));
            icons::paint(ui.painter(), Icon::Play, tri, p.on_accent);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::PlayList(songs.clone(), 0));
            }
        }
        let a = Artist {
            id: url_entry,
            name: title,
            avatar: url,
            url: self.page.link.clone(),
        };
        if data.is_some() {
            self.follow_button(ui, pos2(x + 152.0, y + 26.0), a, acts);
        }
        ui.add_space(8.0);
        let (bar, _) = ui.allocate_exact_size(vec2(r.width(), 40.0), Sense::hover());
        let (mut bx, by) = (bar.left(), bar.top() + 6.0);
        let bid = |k: &str| ui.id().with(("tube_artist", k));
        let (radio, link, web) = (bid("radio"), bid("link"), bid("web"));
        if let Some(seed) = songs.first() {
            if small_btn(ui, &mut bx, by, Icon::Radio, t!("Radyo", "Radio"), false, radio).clicked() {
                acts.push(Act::Radio(seed.clone()));
            }
        }
        if let Some(u) = self.page.link.clone() {
            if small_btn(
                ui,
                &mut bx,
                by,
                Icon::Share,
                t!("Bağlantı", "Copy link"),
                false,
                link,
            )
            .clicked()
            {
                acts.push(Act::Copy(u.clone()));
            }
            if small_btn(ui, &mut bx, by, Icon::Forward, "", false, web)
                .on_hover_text(t!("YouTube Music'te aç", "Open on YouTube Music"))
                .clicked()
            {
                acts.push(Act::Url(u));
            }
        }
        ui.add_space(14.0);
    }

    fn tube_shelves(&mut self, ui: &mut egui::Ui, at: &At, data: &yt::Page, acts: &mut Vec<Act>) {
        let single = matches!(at, At::Search(k) if *k != Kind::All) || matches!(at, At::Shelf { .. });
        for (k, s) in data.shelves.iter().enumerate() {
            let whole = single && data.shelves.len() == 1;
            self.tube_shelf(ui, k, s, whole, acts);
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

    /// `whole`: sayfanın tek rafı, aşağı doğru açılır; değilse yana kayan raf
    fn tube_shelf(&mut self, ui: &mut egui::Ui, k: usize, s: &Shelf, whole: bool, acts: &mut Vec<Act>) {
        if !s.title.is_empty() {
            let all = s.all.as_ref().map(|_| t!("Tümünü gör", "View all"));
            if self.section_head(ui, &s.title, all) {
                match &s.all {
                    Some(All::Page(u)) => self.open_tube_url(u.clone(), s.title.clone(), None),
                    Some(All::Found(kind)) => {
                        let q = self.page.search_q.clone();
                        self.tube_search(q, *kind);
                    }
                    None => {}
                }
            }
        }
        let (songs, place) = songs_of(&s.items);
        let w = ui.available_width();
        if s.rows && songs.len() == s.items.len() {
            let cols = if whole {
                1
            } else {
                ((w / 380.0) as usize).clamp(1, 3)
            };
            let n = if whole {
                songs.len()
            } else {
                songs.len().min(cols * 4)
            };
            self.song_cells(ui, ("tube", k), &songs, n, cols, true, acts);
            ui.add_space(22.0);
            return;
        }
        let card = vec2(super::home::CARD, super::home::CARD + 50.0);
        let mut draw = |s2: &mut Self, ui: &mut egui::Ui, r: Rect, i: usize| match (&s.items[i], place[i]) {
            (Item::Track(_), Some(at)) => s2.track_card(ui, r, &songs, at, acts),
            (Item::Entry(e), _) => s2.entry_card(ui, r, e, acts),
            _ => {}
        };
        if !whole {
            self.carousel(ui, &format!("tube{k}"), card, s.items.len(), draw);
            return;
        }
        let gap = 18.0;
        let cols = ((w + gap) / (card.x + gap)).floor().max(1.0) as usize;
        let side = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let cell = vec2(side.min(card.x * 1.2), side.min(card.x * 1.2) + 50.0);
        for (row, _) in s.items.chunks(cols).enumerate() {
            let (line, _) = ui.allocate_exact_size(vec2(w, cell.y + 14.0), Sense::hover());
            if !ui.is_rect_visible(line) {
                continue;
            }
            for c in 0..cols.min(s.items.len() - row * cols) {
                let min = line.min + vec2(c as f32 * (side + gap), 0.0);
                draw(self, ui, Rect::from_min_size(min, cell), row * cols + c);
            }
        }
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

    /// Izgaraya dizilmiş şarkı satırları; `long`: süre ve dinlenme de yazar
    #[allow(clippy::too_many_arguments)]
    pub(super) fn song_cells(
        &mut self,
        ui: &mut egui::Ui,
        salt: impl std::hash::Hash,
        list: &[Track],
        n: usize,
        cols: usize,
        long: bool,
        acts: &mut Vec<Act>,
    ) {
        let p = theme::p();
        let w = ui.available_width();
        let gap = 10.0;
        let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let rows = n.div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (ROW + gap)), Sense::hover());
        let base = ui.id().with(salt);
        for (i, t) in list.iter().enumerate().take(n) {
            let at = vec2((i % cols) as f32 * (cw + gap), (i / cols) as f32 * (ROW + gap));
            let r = Rect::from_min_size(area.min + at, vec2(cw, ROW));
            if !ui.is_rect_visible(r) {
                continue;
            }
            let resp = ui.interact(r, base.with(("qp", t.id, i)), drag_sense(ui));
            self.drag_source(&resp, t, DragSrc::Other);
            let hov = ui.rect_contains_pointer(r) && self.drag.is_none();
            ui.painter()
                .rect_filled(r, theme::r(2.0, 10.0), if hov { p.surface_hi } else { p.card });
            let art = Rect::from_min_size(r.min, vec2(ROW, ROW));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, art.shrink(theme::r(0.0, 6.0)), tex, t.id, 0.0, false);
            let is_cur = self.is_current(t);
            if hov {
                ui.painter().circle_filled(art.center(), 15.0, p.accent);
                let icon = match is_cur && self.is_playing() {
                    true => Icon::Pause,
                    false => Icon::Play,
                };
                let at = Rect::from_center_size(art.center() + vec2(1.0, 0.0), vec2(10.0, 12.0));
                icons::paint(ui.painter(), icon, at, p.on_accent);
            }
            let has = self.in_lists.contains(&t.id);
            let mut right = r.right() - 12.0;
            if long && t.duration_ms() > 0 {
                let at = pos2(r.right() - 12.0, r.center().y);
                let text = fmt_time(t.duration_ms());
                let used =
                    ui.painter()
                        .text(at, Align2::RIGHT_CENTER, text, theme::regular(12.0), p.secondary);
                right = used.left() - 10.0;
            }
            let plus = Rect::from_center_size(pos2(right - 12.0, r.center().y), vec2(28.0, 28.0));
            if hov || has {
                right -= 34.0;
            }
            let tw = right - art.right();
            let c = if is_cur { p.accent } else { p.text };
            let mut tx = art.right() + 6.0;
            if long && t.is_explicit() {
                tx += widgets::explicit_badge(ui.painter(), pos2(tx, r.center().y - 9.0));
            }
            ui.painter().galley(
                pos2(tx, r.center().y - 17.0),
                one_line(ui, t.title(), theme::bold(13.0), c, tw - (tx - art.right() - 6.0)),
                c,
            );
            let mut sub = t.artist().to_owned();
            if long {
                sub.extend(t.note().map(|n| format!("  ·  {n}")));
                let plays = t.playback_count.map(fmt_count);
                sub.extend(plays.map(|n| tf!("  ·  {} dinlenme", "  ·  {} plays", n)));
            }
            ui.painter().galley(
                pos2(art.right() + 6.0, r.center().y + 2.0),
                one_line(ui, &sub, theme::regular(12.0), p.secondary, tw),
                p.secondary,
            );
            resp.context_menu(|ui| self.track_menu(ui, t, None, acts));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::PlayList(list.to_vec(), i));
            }
            if hov || has {
                self.add_button(ui, plus, t, base.with(("qp_add", t.id, i)), false);
            }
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

/// Sayfanın devamını ekle; aramada satırlar tek rafta toplanır
fn join(all: &mut yt::Page, new: yt::Page, search: bool) {
    all.next = new.next;
    match all.shelves.last_mut().filter(|_| search) {
        Some(last) => last.items.extend(new.shelves.into_iter().flat_map(|s| s.items)),
        None => all.shelves.extend(new.shelves),
    }
}
