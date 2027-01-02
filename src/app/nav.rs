//! Rust, app/nav.rs, sayfa geçmişi — geri/ileri (üst çubuktaki oklar, Alt+←/→, farenin yan tuşları).
//! Sayfalar bırakıldığı yerden açılır; "şimdi çalıyor" ekranı da geçmişin bir adımı sayılır.

use super::{LibTab, Page, SearchKind, View};
use crate::sc::ProfileTab;
use eframe::egui;

/// Geri tuşuyla dönülebilecek sayfa sayısı
const HISTORY_MAX: usize = 30;

impl super::App {
    /// Yeni sayfa aç; açık olan geçmişe eklenir
    pub(super) fn navigate(&mut self, page: Page) {
        self.leave_page();
        self.close_now();
        let old = std::mem::replace(&mut self.page, page);
        self.back_stack.push(old);
        if self.back_stack.len() > HISTORY_MAX {
            self.back_stack.remove(0);
        }
        self.fwd_stack.clear();
        self.scroll_to = Some(0.0);
    }

    /// Önceki sayfaya dön; geçmiş boşsa `false`
    pub(super) fn go_back(&mut self) -> bool {
        self.step(false)
    }

    pub(super) fn go_forward(&mut self) -> bool {
        self.step(true)
    }

    fn step(&mut self, forward: bool) -> bool {
        let locals = &self.locals;
        let from = if forward {
            &mut self.fwd_stack
        } else {
            &mut self.back_stack
        };
        // bu arada silinmiş bir listenin sayfasına dönülmez
        let gone = |p: &Page| p.local.is_some_and(|id| !locals.iter().any(|l| l.id == id));
        let target = loop {
            match from.pop() {
                Some(p) if gone(&p) => {}
                other => break other,
            }
        };
        let Some(target) = target else { return false };
        self.leave_page();
        let old = std::mem::replace(&mut self.page, target);
        if forward {
            self.back_stack.push(old);
        } else {
            self.fwd_stack.push(old);
        }
        self.enter_page();
        true
    }

    pub(super) fn go_home(&mut self) {
        if self.settings.tube {
            self.open_tube_home();
            return;
        }
        if self.page.view != View::Home {
            self.navigate(Page::simple(View::Home));
        }
    }

    /// Geri: önce komut paleti ya da "şimdi çalıyor" kapanır, bilmecede bir adım geri gidilir, sonra önceki sayfaya
    pub(super) fn nav_back(&mut self) {
        if self.mini || self.palette.take().is_some() {
            return;
        }
        if self.now.open {
            self.close_now();
            self.now.reopen = true;
        } else if self.page.view != View::Quiz || !self.quiz_back() {
            self.go_back();
        }
    }

    pub(super) fn nav_forward(&mut self) {
        if self.mini || self.palette.is_some() {
            return;
        }
        if std::mem::take(&mut self.now.reopen) && !self.now.open {
            self.show_now();
        } else {
            self.go_forward();
        }
    }

    /// Farenin yan tuşlarını egui görmeden al: yoksa imlecin altındaki dalga formu ya da
    /// kaydırıcı da sürüklenmiş sayılır
    pub(super) fn take_side_buttons(&mut self, raw: &mut egui::RawInput) {
        use egui::PointerButton::{Extra1, Extra2};
        raw.events.retain(|e| match e {
            egui::Event::PointerButton {
                button: button @ (Extra1 | Extra2),
                pressed,
                ..
            } => {
                if *pressed {
                    self.side_buttons.push(*button);
                }
                false
            }
            _ => true,
        });
    }

    pub(super) fn handle_side_buttons(&mut self) {
        for b in std::mem::take(&mut self.side_buttons) {
            if b == egui::PointerButton::Extra1 {
                self.nav_back();
            } else {
                self.nav_forward();
            }
        }
    }

    /// Ayrılırken: süren yükleme başka sayfaya yazılmasın, dönünce baştan istensin
    fn leave_page(&mut self) {
        let p = &mut self.page;
        p.under_now = self.now.open;
        p.pending |= self.searching || p.comments_busy || (p.view == View::Profile && p.profile.is_none());
        self.search_seq += 1;
        self.searching = false;
        self.now.reopen = false;
        self.picker = None;
        self.ctx.memory_mut(|m| m.close_popup());
    }

    /// Geçmişten gelen sayfa: kaldığı yer ve süzgeci korunur, uygulamadaki listeler tazelenir
    fn enter_page(&mut self) {
        let (scroll, filter) = (self.page.scroll, self.page.filter.clone());
        self.close_now();
        self.now.open = self.page.under_now;
        let found = matches!(self.tube_at(), Some(super::tube::At::Search(_)));
        if self.page.view == View::Search || found {
            self.query = self.page.search_q.clone();
        }
        if std::mem::take(&mut self.page.pending) {
            self.refresh_page();
        } else {
            self.sync_page();
        }
        self.page.filter = filter;
        self.scroll_to = Some(scroll);
    }

    /// Sayfadaki kopyayı uygulamada tutulan listelerle eşitle
    fn sync_page(&mut self) {
        match (self.page.view, self.page.lib_tab) {
            (View::Tracks, _) => {
                self.refresh_local_page();
            }
            (View::Library, LibTab::Likes) => self.refresh_likes_page(),
            (View::Library, LibTab::Following) => self.refresh_follows_page(),
            (View::Library, LibTab::Offline) => self.page.tracks = self.offline.clone(),
            (View::Library, LibTab::Files) => self.refresh_files_page(),
            (View::Library, LibTab::History) => self.page.tracks = self.history.clone(),
            _ => {}
        }
    }

    /// F5 ya da yarım kalmış sayfaya dönüş: açık sayfayı yeniden yükle
    pub(super) fn refresh_page(&mut self) {
        match self.page.view {
            View::Home => self.refresh_home(),
            View::Feed => self.load_feed(),
            View::Library => self.open_lib_tab(self.page.lib_tab),
            View::Search => self.run_search(self.page.search_kind),
            View::Track => self.load_track_page(),
            View::Tube => self.load_tube(),
            View::Profile => {
                self.load_profile_info();
                self.load_profile_tab(self.page.prof_tab);
            }
            View::Tracks if self.page.local.is_none() => {
                if let Some(url) = self.page.link.clone() {
                    self.load_link(url);
                }
            }
            _ => {}
        }
    }

    /// Arama sonuçlarında tür sekmesi; geri tuşu önceki türe döner
    pub(super) fn switch_search(&mut self, kind: SearchKind) {
        let mut page = Page::simple(View::Search);
        page.search_q = self.page.search_q.clone();
        self.navigate(page);
        self.run_search(kind);
    }

    /// Profil sekmesi; başlık ve kaydırma yeri korunur, geri tuşu önceki sekmeye döner
    pub(super) fn switch_profile_tab(&mut self, tab: ProfileTab) {
        let cur = &self.page;
        let scroll = cur.scroll;
        let page = Page {
            title: cur.title.clone(),
            label: cur.label.clone(),
            link: cur.link.clone(),
            art: cur.art.clone(),
            art_kind: cur.art_kind,
            user: cur.user,
            profile: cur.profile.clone(),
            ..Page::simple(View::Profile)
        };
        self.navigate(page);
        self.scroll_to = Some(scroll);
        if self.page.profile.is_none() {
            self.load_profile_info();
        }
        self.load_profile_tab(tab);
    }
}
