//! Rust, app/tidy.rs, liste düzenleme — birden çok şarkı seçme (Ctrl, Shift, kutucuk), altta toplu işlem çubuğu, kopyala ve
//! yapıştır, sıralama menüsü, kopyaları bulma

use super::widgets;
use super::{App, LocalDialog, Msg, NoticeAct, View};
use crate::icons::{self, Icon};
use crate::local::{self, Sort};
use crate::order;
use crate::sc::Track;
use crate::stats::Heard;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Align2, Event, Key, Modifiers, Rect, Sense};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Yapıştırılan metinde en çok bu kadar bağlantı
const LINKS: usize = 100;

#[derive(Default)]
pub(super) struct Tidy {
    pub sel: HashSet<u64>,
    /// Shift'in başladığı şarkı
    anchor: Option<u64>,
    /// seçim hangi sayfada yapıldı
    page: u64,
    /// basılan satır (görünen sıra) ve o anki tuşlar
    pub hit: Option<(usize, Modifiers)>,
    /// yalnızca kopyalar gösteriliyor: küme küme, saklanacak olan başta
    pub copies: Option<Vec<Vec<u64>>>,
    /// panoya koyduklarımız: metni ve parçaları
    clip: Option<(String, Vec<Track>)>,
    /// yapıştırılan bağlantılar çözülüyor
    busy: bool,
    /// bu bilgisayarda kaç kez ve en son ne zaman dinlendi
    pub heard: Rc<HashMap<u64, Heard>>,
}

impl Tidy {
    pub fn on(&self) -> bool {
        !self.sel.is_empty()
    }

    pub fn clear(&mut self) {
        self.sel.clear();
        self.anchor = None;
        self.copies = None;
    }
}

pub(super) fn sort_name(s: Sort) -> &'static str {
    match s {
        Sort::Own => t!("Kendi sırası", "Its own order"),
        Sort::Title => t!("Ada göre", "By title"),
        Sort::Artist => t!("Sanatçıya göre", "By artist"),
        Sort::Length => t!("Süreye göre", "By length"),
        Sort::Plays => t!("En çok dinlediğim", "Most played by me"),
        Sort::Recent => t!("En son dinlediğim", "Last played by me"),
    }
}

/// Yapıştırılacak metin: bağlantı varsa bağlantı, yoksa "Sanatçı - Şarkı"
fn line_of(t: &Track) -> String {
    match &t.permalink_url {
        Some(u) => u.clone(),
        None => format!("{} - {}", t.artist(), t.title()),
    }
}

/// Metindeki SoundCloud bağlantıları
fn links(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|w| w.contains("soundcloud.com/"))
        .map(|w| w.trim_matches(['<', '>', '"', ',', '(', ')']).to_owned())
        .take(LINKS)
        .collect()
}

/// Çubuktaki simgeli düğme
fn bar_btn(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    let p = theme::p();
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::bold(13.0), p.text);
    let w = 32.0 + if label.is_empty() { 0.0 } else { g.size().x + 8.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, theme::r(4.0, 16.0), p.surface_hi);
    }
    let at = Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), vec2(14.0, 14.0));
    icons::paint(ui.painter(), icon, at, p.text);
    if !label.is_empty() {
        let at = pos2(r.left() + 29.0, r.center().y - g.size().y / 2.0);
        ui.painter().galley(at, g, p.text);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    /// Sayfa değiştiyse seçim düşer
    pub(super) fn sync_tidy(&mut self) {
        let key = match self.page.view {
            View::Tracks => self.page.key(),
            _ => 0,
        };
        if self.tidy.page != key {
            self.tidy.page = key;
            self.tidy.clear();
        }
    }

    /// Seçilenler, ekrandaki sırayla
    fn selected(&self) -> Vec<Track> {
        let on = |t: &&Track| self.tidy.sel.contains(&t.id);
        self.page.tracks.iter().filter(on).cloned().collect()
    }

    /// Sürüklenen şarkı seçilenlerden biriyse hepsi birlikte gider
    pub(super) fn drag_selected(&self, id: u64) -> Vec<Track> {
        match self.tidy.sel.len() > 1 && self.tidy.sel.contains(&id) {
            true => self.selected(),
            false => Vec::new(),
        }
    }

    /// Basılan satırı işle; `shown`: ekrandaki sıra
    pub(super) fn take_hit(&mut self, shown: &[usize]) {
        let Some((n, m)) = self.tidy.hit.take() else {
            return;
        };
        let id_at = |k: usize| shown.get(k).and_then(|i| self.page.tracks.get(*i)).map(|t| t.id);
        let Some(id) = id_at(n) else { return };
        let from = self
            .tidy
            .anchor
            .filter(|_| m.shift)
            .and_then(|a| (0..shown.len()).find(|k| id_at(*k) == Some(a)));
        if let Some(a) = from {
            let range: Vec<u64> = (a.min(n)..=a.max(n)).filter_map(id_at).collect();
            self.tidy.sel.extend(range);
            return;
        }
        if !self.tidy.sel.remove(&id) {
            self.tidy.sel.insert(id);
        }
        self.tidy.anchor = Some(id);
    }

    /// Yazı yazılmıyorken: Ctrl+A, Delete, Esc, kopyala, kes, yapıştır. Tuş işlendiyse true
    pub(super) fn tidy_keys(&mut self, ctx: &egui::Context) -> bool {
        let (mut copy, mut cut, mut paste) = (false, false, None);
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    Event::Copy => copy = true,
                    Event::Cut => cut = true,
                    Event::Paste(s) => paste = Some(s.clone()),
                    _ => {}
                }
            }
        });
        let act = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        let here = self.page.view == View::Tracks && !self.now.open && !self.mini;
        if here && act(Modifiers::COMMAND, Key::A) {
            self.select_shown();
            return true;
        }
        if let Some(text) = paste {
            self.paste_text(&text);
            return true;
        }
        if here && self.tidy.on() {
            if copy || cut {
                let list = self.selected();
                self.copy_tracks(list, !cut);
            }
            let gone = act(Modifiers::NONE, Key::Delete) || act(Modifiers::NONE, Key::Backspace);
            if cut || gone {
                self.remove_selected();
            }
            if act(Modifiers::NONE, Key::Escape) {
                self.tidy.clear();
            }
            if act(Modifiers::NONE, Key::Enter) {
                self.play_selected();
            }
            return copy || cut || gone;
        }
        if copy {
            // seçim yokken: çalan şarkının bağlantısı, Shift ile adı
            if let Some(t) = self.current().cloned() {
                let name = ctx.input(|i| i.modifiers.shift) || t.permalink_url.is_none();
                let text = match name {
                    true => format!("{} - {}", t.artist(), t.title()),
                    false => line_of(&t),
                };
                self.ctx.copy_text(text);
                let msg = match name {
                    true => t!("Şarkının adı kopyalandı", "Copied the song's name"),
                    false => t!(
                        "Çalan şarkının bağlantısı kopyalandı",
                        "Copied the playing song's link"
                    ),
                };
                self.notify(msg, false);
            }
        }
        copy
    }

    /// Süzgeçten geçen her şey
    pub(super) fn select_shown(&mut self) {
        let ids: Vec<u64> = self
            .shown_rows()
            .iter()
            .map(|i| self.page.tracks[*i].id)
            .collect();
        self.tidy.sel.extend(ids);
    }

    /// Sayfada gösterilen satırlar: süzgeç ya da yalnızca kopyalar
    pub(super) fn shown_rows(&self) -> Vec<usize> {
        let tracks = &self.page.tracks;
        if let Some(groups) = &self.tidy.copies {
            let at: HashMap<u64, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
            return groups
                .iter()
                .flatten()
                .filter_map(|id| at.get(id).copied())
                .collect();
        }
        let filter = self.page.filter.to_lowercase();
        (0..tracks.len())
            .filter(|&i| {
                let t = &tracks[i];
                let note = || {
                    self.note_for(t.id)
                        .is_some_and(|n| n.to_lowercase().contains(&filter))
                };
                filter.is_empty()
                    || t.title().to_lowercase().contains(&filter)
                    || t.artist().to_lowercase().contains(&filter)
                    || note()
            })
            .collect()
    }

    // ---------- toplu işlemler

    fn play_selected(&mut self) {
        let list = self.selected();
        let from = self.origin_here();
        if let Some(i) = list.iter().position(|t| self.can_play(t)) {
            self.play_list_from(list, i, from);
            self.tidy.clear();
        }
    }

    pub(super) fn copy_tracks(&mut self, list: Vec<Track>, say: bool) {
        if list.is_empty() {
            return;
        }
        let text = list.iter().map(line_of).collect::<Vec<_>>().join("\n");
        self.ctx.copy_text(text.clone());
        if say {
            self.notify(
                tf!(
                    "{} şarkı kopyalandı; bir listeni açıp Ctrl+V ile yapıştır",
                    "Copied {} songs; open a playlist and press Ctrl+V",
                    list.len()
                ),
                false,
            );
        }
        self.tidy.clip = Some((text, list));
    }

    /// Ctrl+V: kendi listendeyken içine ekler; başka yerde bağlantıyı açar
    fn paste_text(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").trim().to_owned();
        if text.is_empty() {
            return;
        }
        let into = self.page.local.filter(|id| !self.is_ruled(*id) && !self.now.open);
        if let Some(id) = into {
            if let Some((_, list)) = self.tidy.clip.as_ref().filter(|c| c.0 == text) {
                return self.add_many(id, list.clone());
            }
            let links = links(&text);
            if !links.is_empty() {
                if self.tidy.busy {
                    return;
                }
                self.tidy.busy = true;
                self.notify(t!("Bağlantılar açılıyor…", "Opening the links…"), false);
                let sc = self.sc.clone();
                self.spawn(move || {
                    let (mut list, mut bad) = (Vec::new(), 0);
                    for l in &links {
                        match sc.resolve(l) {
                            Ok((_, v)) => list.extend(v),
                            Err(_) => bad += 1,
                        }
                    }
                    Msg::Pasted { id, list, bad }
                });
                return;
            }
        }
        // adlar listesi ya da başka servisin bağlantısı: içe aktarma penceresi
        let many = text
            .lines()
            .filter(|l| l.contains(" - ") || l.contains(" – "))
            .count()
            > 1;
        if links(&text).len() == 1 || crate::import::detect(&text).is_some() {
            self.query = text;
            self.submit_search();
            self.query.clear();
        } else if many {
            self.open_importer(text);
        }
    }

    pub(super) fn pasted(&mut self, id: u64, list: Vec<Track>, bad: usize) {
        self.tidy.busy = false;
        if list.is_empty() {
            let n = bad.max(1);
            self.notify(tf!("{} bağlantı açılamadı", "Couldn't open {} links", n), true);
            return;
        }
        self.add_many(id, list);
    }

    /// Birden çok şarkıyı listeye ekle; "Geri al" listeyi eski hâline getirir
    pub(super) fn add_many(&mut self, id: u64, tracks: Vec<Track>) {
        let Some(l) = self.locals.iter_mut().find(|l| l.id == id) else {
            return;
        };
        let before = l.clone();
        let total = tracks.len();
        let new: Vec<Track> = tracks
            .into_iter()
            .filter(|t| local::add_track(l, t.clone()))
            .collect();
        let (name, offline, n) = (l.name.clone(), l.offline, new.len());
        if n == 0 {
            let msg = tf!(
                "Hepsi zaten “{}” listesinde",
                "All of them are already in “{}”",
                name
            );
            return self.notify(msg, false);
        }
        self.save_locals();
        if offline {
            self.pin(new);
        }
        let mut msg = tf!(
            "{} şarkı “{}” listesine eklendi",
            "Added {} songs to “{}”",
            n,
            name
        );
        if n < total {
            msg += &tf!(" ({} tanesi zaten vardı)", " ({} were already there)", total - n);
        }
        self.notify_with(
            msg,
            vec![
                (t!("Geri al", "Undo"), NoticeAct::RestoreList(Box::new(before))),
                (t!("Listeyi aç", "Open it"), NoticeAct::OpenList(id)),
            ],
        );
    }

    /// Seçilenleri açık olan kendi listenden çıkar
    fn remove_selected(&mut self) {
        let Some(id) = self.page.local.filter(|id| !self.is_ruled(*id)) else {
            self.tidy.copies = None;
            return;
        };
        let sel = std::mem::take(&mut self.tidy.sel);
        self.tidy.clear();
        let Some(l) = self.locals.iter_mut().find(|l| l.id == id) else {
            return;
        };
        let before = l.clone();
        l.tracks.retain(|t| !sel.contains(&t.id));
        let n = before.tracks.len() - l.tracks.len();
        if n == 0 {
            return;
        }
        let name = l.name.clone();
        self.save_locals();
        self.notify_with(
            tf!(
                "{} şarkı “{}” listesinden çıkarıldı",
                "Removed {} songs from “{}”",
                n,
                name
            ),
            vec![(t!("Geri al", "Undo"), NoticeAct::RestoreList(Box::new(before)))],
        );
    }

    pub(super) fn restore_list(&mut self, old: local::LocalList) {
        if let Some(l) = self.locals.iter_mut().find(|l| l.id == old.id) {
            *l = old;
            self.save_locals();
        }
    }

    fn like_selected(&mut self) {
        let list: Vec<Track> = self
            .selected()
            .into_iter()
            .filter(|t| !self.is_liked(t.id))
            .collect();
        let n = list.len();
        for t in list.into_iter().rev() {
            self.like_ids.insert(t.id);
            self.likes.insert(0, t);
        }
        local::save_likes(&self.likes);
        self.tidy.clear();
        let msg = match n {
            0 => t!("Hepsini zaten beğenmişsin", "You already like all of them").to_owned(),
            n => tf!("{} şarkı beğenilere eklendi", "Added {} songs to your likes", n),
        };
        self.notify(msg, false);
    }

    /// Seçim varken alttaki çubuk
    pub(super) fn tidy_bar(&mut self, ctx: &egui::Context) {
        let show = self.tidy.on() || self.tidy.copies.is_some();
        if !show || self.page.view != View::Tracks || self.now.open {
            return;
        }
        let p = theme::p();
        let list = self.selected();
        let ms: u64 = list.iter().map(Track::duration_ms).sum();
        let own = self.page.local.filter(|id| !self.is_ruled(*id));
        let copies = self.tidy.copies.is_some();
        let wide = ctx.screen_rect().width() > 1000.0;
        let name = |s: &'static str| if wide { s } else { "" };
        egui::Area::new(egui::Id::new("tidy_bar"))
            .anchor(
                Align2::CENTER_BOTTOM,
                vec2(0.0, -super::playerbar::bar_h() - 14.0),
            )
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                widgets::popup_frame()
                    .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                    .rounding(theme::r(6.0, 23.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.add_space(8.0);
                            let text = match (copies, list.len()) {
                                (true, 0) => t!("Kopyalar", "Copies").to_owned(),
                                (true, n) => tf!("{} fazla kopya seçili", "{} spare copies selected", n),
                                (_, n) => tf!("{} şarkı · {}", "{} songs · {}", n, fmt_time(ms)),
                            };
                            // düğmelerle aynı boyda yer tut: yazı ortalansın
                            let g = ui.painter().layout_no_wrap(text, theme::bold(13.5), p.accent);
                            let (r, _) = ui.allocate_exact_size(vec2(g.size().x, 32.0), Sense::hover());
                            ui.painter()
                                .galley(r.left_center() - vec2(0.0, g.size().y / 2.0), g, p.accent);
                            ui.add_space(8.0);
                            if !copies {
                                if bar_btn(ui, Icon::Play, name(t!("Çal", "Play"))).clicked() {
                                    self.play_selected();
                                }
                                if bar_btn(ui, Icon::Queue, name(t!("Sıraya", "Queue")))
                                    .on_hover_text(t!("Sıraya ekle", "Add to queue"))
                                    .clicked()
                                {
                                    self.add_many_to_queue(list.clone());
                                    self.tidy.clear();
                                }
                                self.bar_lists(ui, name(t!("Listeye", "Playlist")), &list);
                                if bar_btn(ui, Icon::HeartLine, "")
                                    .on_hover_text(t!("Hepsini beğen", "Like all"))
                                    .clicked()
                                {
                                    self.like_selected();
                                }
                                if bar_btn(ui, Icon::Download, "")
                                    .on_hover_text(t!("Çevrimdışı sakla", "Save for offline"))
                                    .clicked()
                                {
                                    self.pin(list.clone());
                                    self.tidy.clear();
                                }
                                if bar_btn(ui, Icon::Copy, "")
                                    .on_hover_text(t!("Kopyala (Ctrl+C)", "Copy (Ctrl+C)"))
                                    .clicked()
                                {
                                    self.copy_tracks(list.clone(), true);
                                }
                            }
                            if own.is_some()
                                && !list.is_empty()
                                && bar_btn(ui, Icon::Trash, if copies { t!("Çıkar", "Remove") } else { "" })
                                    .on_hover_text(t!(
                                        "Bu listeden çıkar (Delete)",
                                        "Remove from this playlist (Delete)"
                                    ))
                                    .clicked()
                            {
                                self.remove_selected();
                            }
                            if bar_btn(ui, Icon::Close, "")
                                .on_hover_text(t!("Bitir (Esc)", "Done (Esc)"))
                                .clicked()
                            {
                                self.tidy.clear();
                            }
                        });
                    });
            });
        if copies && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.tidy.clear();
        }
    }

    /// "Listeye" düğmesi: listeler yukarı açılır
    fn bar_lists(&mut self, ui: &mut egui::Ui, label: &str, list: &[Track]) {
        let resp = bar_btn(ui, Icon::Plus, label).on_hover_text(t!("Bir listene ekle", "Add to a playlist"));
        let popup = ui.id().with("tidy_lists");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let names: Vec<(u64, String)> = self
            .locals
            .iter()
            .filter(|l| l.rule.is_none() && Some(l.id) != self.page.local)
            .map(|l| (l.id, l.name.clone()))
            .collect();
        let mut pick = None;
        egui::popup_above_or_below_widget(
            ui,
            popup,
            &resp,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(210.0);
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (id, name) in &names {
                        if ui.button(name).clicked() {
                            pick = Some(Some(*id));
                        }
                    }
                });
                if !names.is_empty() {
                    ui.separator();
                }
                if ui.button(t!("Yeni liste…", "New playlist…")).clicked() {
                    pick = Some(None);
                }
            },
        );
        match pick {
            Some(Some(id)) => self.add_many(id, list.to_vec()),
            Some(None) => {
                self.local_dialog = Some(LocalDialog::New {
                    name: String::new(),
                    tracks: list.to_vec(),
                })
            }
            None => return,
        }
        self.tidy.clear();
    }

    // ---------- sıralama

    /// Listenin parçaları kendi sıralamasıyla
    pub(super) fn list_tracks(&self, id: u64) -> Vec<Track> {
        let Some(l) = self.locals.iter().find(|l| l.id == id) else {
            return Vec::new();
        };
        order::order(&l.tracks, l.sort, l.down, &self.tidy.heard)
            .into_iter()
            .map(|i| l.tracks[i].clone())
            .collect()
    }

    /// Kendi listende hatırlanır; başka sayfalarda yalnızca şimdilik
    pub(super) fn set_sort(&mut self, by: Sort, down: bool) {
        match self.page.local {
            Some(id) => {
                if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
                    (l.sort, l.down) = (by, down);
                    self.save_locals();
                }
            }
            None => {
                (self.page.sort, self.page.down) = (by, down);
                self.sort_page();
            }
        }
    }

    /// Kendi listen olmayan sayfayı seçilen sıraya koy; asıl sırası `plain`de durur
    pub(super) fn sort_page(&mut self) {
        let g = &mut self.page;
        let plain = g.sort == Sort::Own && !g.down;
        if g.plain.is_empty() {
            if plain {
                return;
            }
            g.plain = g.tracks.iter().map(|t| t.id).collect();
        } else {
            let at: HashMap<u64, usize> = g.plain.iter().enumerate().map(|(i, id)| (*id, i)).collect();
            g.tracks
                .sort_by_key(|t| at.get(&t.id).copied().unwrap_or(usize::MAX));
            // sonradan yüklenenler
            g.plain = g.tracks.iter().map(|t| t.id).collect();
        }
        let o = order::order(&g.tracks, g.sort, g.down, &self.tidy.heard);
        let mut old: Vec<Option<Track>> = std::mem::take(&mut g.tracks).into_iter().map(Some).collect();
        g.tracks = o.into_iter().filter_map(|i| old[i].take()).collect();
        if plain {
            g.plain.clear();
        }
    }

    /// Görünen sırayı listenin kendi sırası yap
    fn keep_order(&mut self, id: u64) {
        let tracks = self.list_tracks(id);
        let Some(l) = self.locals.iter_mut().find(|l| l.id == id) else {
            return;
        };
        let before = l.clone();
        (l.tracks, l.sort, l.down) = (tracks, Sort::Own, false);
        self.save_locals();
        self.notify_with(
            t!(
                "Listenin sırası artık bu; sürükleyerek değiştirebilirsin",
                "This is now the playlist's own order; drag to change it"
            ),
            vec![(t!("Geri al", "Undo"), NoticeAct::RestoreList(Box::new(before)))],
        );
    }

    fn find_copies(&mut self) {
        let score = |t: &Track| {
            let heard = self.tidy.heard.get(&t.id).map_or(0, |h| h.plays as i64);
            let good = t.is_playable() && !t.is_preview();
            i64::from(good) * 1_000_000 + i64::from(self.is_liked(t.id)) * 10_000 + heard
        };
        let groups = order::copies(&self.page.tracks, score);
        if groups.is_empty() {
            self.notify(
                t!(
                    "Bu listede aynı şarkıdan iki tane yok",
                    "No song is in this playlist twice"
                ),
                false,
            );
            return;
        }
        let id = |i: &usize| self.page.tracks[*i].id;
        self.tidy.sel = groups.iter().flat_map(|g| g[1..].iter().map(id)).collect();
        self.tidy.copies = Some(groups.iter().map(|g| g.iter().map(id).collect()).collect());
        self.page.filter.clear();
        self.scroll_to = Some(0.0);
    }

    /// "Sırala" düğmesinin menüsü
    pub(super) fn sort_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(230.0);
        let (by, down) = (self.page.sort, self.page.down);
        let own = self.page.local.filter(|id| !self.is_ruled(*id));
        let ruled = self.page.local.is_some() && own.is_none();
        for s in [
            Sort::Own,
            Sort::Title,
            Sort::Artist,
            Sort::Length,
            Sort::Plays,
            Sort::Recent,
        ] {
            let name = match (s, ruled) {
                (Sort::Own, true) => t!("Kuralın sırası", "The rule's order"),
                _ => sort_name(s),
            };
            if ui.selectable_label(by == s, name).clicked() {
                self.set_sort(s, false);
            }
        }
        ui.separator();
        if ui.selectable_label(down, t!("Tersten", "Reversed")).clicked() {
            self.set_sort(by, !down);
        }
        if let Some(id) = own {
            if (by, down) != (Sort::Own, false)
                && ui
                    .selectable_label(false, t!("Bu sırayı kalıcı yap", "Keep this order"))
                    .clicked()
            {
                self.keep_order(id);
            }
        }
        ui.separator();
        if ui
            .selectable_label(false, t!("Hepsini seç (Ctrl+A)", "Select all (Ctrl+A)"))
            .clicked()
        {
            self.select_shown();
        }
        if own.is_some()
            && ui
                .selectable_label(false, t!("Kopyaları bul", "Find copies"))
                .clicked()
        {
            self.find_copies();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_in_pasted_text() {
        let text = "şuna bak: https://soundcloud.com/a/b, bir de\n<https://on.soundcloud.com/xyz> ve https://example.com/c";
        assert_eq!(
            links(text),
            ["https://soundcloud.com/a/b", "https://on.soundcloud.com/xyz"]
        );
        assert!(links("yalnızca yazı").is_empty());
    }
}
