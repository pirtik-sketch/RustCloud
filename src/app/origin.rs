//! Rust, app/origin.rs, çalan sıra nereden başladı — "Sıradaki"nin üstünde ve "Şimdi çalıyor"da yazar,
//! tıklayınca oraya gidilir

use super::library::tab_name;
use super::widgets::one_line;
use super::{App, LibTab, Page, View};
use crate::sc::Track;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Sense};
use std::sync::Arc;

pub(super) struct Origin {
    name: String,
    place: Place,
}

enum Place {
    /// gidilecek bir sayfası yok (radyo, alarm…)
    Nowhere,
    List(u64),
    /// o listenin altındaki öneriler
    Near(u64),
    Lib(LibTab),
    Page(Box<Page>),
}

impl Origin {
    pub(super) fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            place: Place::Nowhere,
        }
    }
}

impl App {
    /// Açık sayfa; parça oradan seçildiyse
    pub(super) fn origin_here(&self) -> Option<Origin> {
        // "şimdi çalıyor"un yan panelinden seçilen, altındaki sayfadan gelmiyor
        if self.now.open {
            return Some(Origin::named(t!("Benzer parçalar", "Related tracks")));
        }
        let g = &self.page;
        let name = match g.view {
            View::Home => t!("Ana Sayfa", "Home").to_owned(),
            View::Feed => t!("Akış", "Feed").to_owned(),
            View::Library => tab_name(g.lib_tab).to_owned(),
            View::Search => tf!("Arama: {}", "Search: {}", g.search_q),
            View::Quiz => t!("Şarkı bilmece", "Name that song").to_owned(),
            View::Explore => t!("Keşfet", "Discover").to_owned(),
            View::Swipe => t!("Kaydırarak keşfet", "Swipe to discover").to_owned(),
            View::Recap => t!("Yılın özeti", "Year in review").to_owned(),
            View::Story => t!("Anıların", "Your memories").to_owned(),
            View::Stats => t!("İstatistiklerin", "Your stats").to_owned(),
            View::Tube => match self.tube_at()? {
                super::tube::At::Search(_) => tf!("Arama: {}", "Search: {}", g.search_q),
                _ => g.title.clone(),
            },
            View::Track => g.track.as_ref()?.title().to_owned(),
            View::Tracks | View::Profile => g.title.clone(),
            View::Settings | View::Visualizer | View::Calm | View::Ears => return None,
        };
        if name.trim().is_empty() {
            return None;
        }
        let place = match (g.view, g.local) {
            (_, Some(id)) => Place::List(id),
            (View::Library, _) => Place::Lib(g.lib_tab),
            _ => {
                let mut page = g.clone();
                page.under_now = false;
                Place::Page(Box::new(page))
            }
        };
        Some(Origin { name, place })
    }

    /// Kendi listelerinden biri
    pub(super) fn origin_list(&self, id: u64) -> Option<Origin> {
        let l = self.locals.iter().find(|l| l.id == id)?;
        Some(Origin {
            name: l.name.clone(),
            place: Place::List(id),
        })
    }

    /// Kendi listenin altındaki öneriler
    pub(super) fn origin_near(&self, id: u64) -> Option<Origin> {
        let l = self.locals.iter().find(|l| l.id == id)?;
        Some(Origin {
            name: tf!("“{}” önerileri", "Suggestions for “{}”", l.name),
            place: Place::Near(id),
        })
    }

    /// Sırayı olduğu gibi değiştir (karıştırma uygulanmaz)
    pub(super) fn swap_queue(&mut self, list: Vec<Track>, origin: Option<Origin>) {
        self.queue = Arc::new(list);
        self.queue_replaced(origin);
    }

    /// Sıra bir sayfadan başlamadı
    pub(super) fn queue_replaced(&mut self, origin: Option<Origin>) {
        self.unshuffled = None;
        self.mixed_in.clear();
        self.queue_from = 0;
        self.origin = origin;
    }

    /// (ad, tıklanınca gidilecek yer var mı)
    pub(super) fn origin_label(&self) -> Option<(String, bool)> {
        let o = self.origin.as_ref().filter(|_| self.cur.is_some())?;
        // liste bu arada yeniden adlandırılmış ya da silinmiş olabilir
        let find = |id: u64| self.locals.iter().find(|l| l.id == id);
        Some(match o.place {
            Place::Nowhere => (o.name.clone(), false),
            Place::List(id) => match find(id) {
                Some(l) => (l.name.clone(), true),
                None => (o.name.clone(), false),
            },
            Place::Near(id) => (o.name.clone(), find(id).is_some()),
            Place::Lib(_) | Place::Page(_) => (o.name.clone(), true),
        })
    }

    /// Sıranın başladığı sayfaya git
    pub(super) fn open_origin(&mut self) {
        let Some(o) = &self.origin else { return };
        self.queue_open = false;
        match &o.place {
            Place::Nowhere => {}
            Place::List(id) | Place::Near(id) => {
                let id = *id;
                if self.page.local == Some(id) {
                    self.close_now();
                } else {
                    self.open_local(id);
                }
            }
            Place::Lib(tab) => {
                let tab = *tab;
                if self.page.view == View::Library && self.page.lib_tab == tab {
                    self.close_now();
                } else {
                    self.open_lib_tab(tab);
                }
            }
            Place::Page(page) => {
                if self.page.key() == page.key() {
                    self.close_now();
                } else {
                    let page = Page::clone(page);
                    self.navigate(page);
                }
            }
        }
    }

    /// "Nereden çalıyor: …" satırı; tıklanınca oraya gider
    pub(super) fn origin_row(&mut self, ui: &mut egui::Ui) {
        let Some((name, opens)) = self.origin_label() else {
            return;
        };
        let p = theme::p();
        let sense = if opens { Sense::click() } else { Sense::hover() };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), sense);
        let lead = t!("Nereden çalıyor:", "Playing from:");
        let g = one_line(ui, lead, theme::regular(12.0), p.secondary, r.width());
        let x = r.left() + g.size().x + 5.0;
        let at = pos2(r.left(), r.center().y - g.size().y / 2.0);
        ui.painter().galley(at, g, p.secondary);
        let c = if opens && resp.hovered() { p.accent } else { p.text };
        let g = one_line(ui, &name, theme::bold(12.0), c, r.right() - x - 4.0);
        let at = pos2(x, r.center().y - g.size().y / 2.0);
        ui.painter().galley(at, g, c);
        if opens && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.open_origin();
        }
    }
}
