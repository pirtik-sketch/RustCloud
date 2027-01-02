//! Rust, app/personal.rs, hesap gerektirmeyen kişisel kitaplık — uygulama içi beğeni ve takip, yerel listeler, çevrimdışı
//! parçalar, "bunu önerme". Hepsi local.rs üzerinden bu bilgisayarda tutulur; SoundCloud hesabı varsa onun yanında çalışır.

use super::otherview::Why;
use super::pages::Act;
use super::{App, LibTab, LocalDialog, Msg, NoticeAct, View};
use crate::local::{self, Artist, LocalList};
use crate::sc::{Entry, EntryKind, Track};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

const PIN_WORKERS: usize = 2;

/// Çevrimdışı indirme kuyruğu
pub(super) struct Pins {
    pub queue: VecDeque<Track>,
    pub busy: usize,
    /// ilerlemesi gösterilen indirme, binde
    pub progress: Arc<AtomicU32>,
    /// bu turda biten / hata veren
    pub done: usize,
    pub failed: usize,
}

impl Default for Pins {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            busy: 0,
            progress: Arc::new(AtomicU32::new(0)),
            done: 0,
            failed: 0,
        }
    }
}

/// `blocked` kümesinde sanatçılar parça kimlikleriyle çakışmasın diye üst bitle işaretlenir
pub(super) fn artist_key(id: u64) -> u64 {
    id | 1 << 63
}

pub(super) fn artist_entry(a: &Artist) -> Entry {
    Entry {
        kind: EntryKind::User(a.id),
        title: a.name.clone(),
        subtitle: t!("Uygulamada takip ediyorsun", "Followed in the app").to_owned(),
        art_url: a.avatar.as_ref().map(|u| u.replacen("-large.", "-t67x67.", 1)),
        url: a.url.clone(),
    }
}

/// Liste sayfasının başlığının üstündeki küçük yazı
fn local_label(ruled: bool) -> &'static str {
    if ruled {
        t!("Kendini yenileyen liste", "Self-refreshing playlist")
    } else {
        t!("Listem", "My playlist")
    }
}

impl App {
    /// Kişisel verilerden hızlı arama kümelerini kur
    pub(super) fn index_personal(&mut self) {
        self.like_ids = self.likes.iter().map(|t| t.id).collect();
        self.follow_ids = self.follows.iter().map(|a| a.id).collect();
        self.index_lists();
        // dosyası silinmiş çevrimdışı parçalar listeden düşsün
        let ids = &self.offline_ids;
        self.offline.retain(|t| ids.contains(&t.id));
    }

    fn index_lists(&mut self) {
        self.in_lists = self
            .locals
            .iter()
            .flat_map(|l| l.tracks.iter().map(|t| t.id))
            .collect();
    }

    // ---------- beğeni

    pub(super) fn is_liked(&self, id: u64) -> bool {
        self.like_ids.contains(&id) || self.liked.contains(&id)
    }

    /// Kalp: uygulama içi beğeniyi aç/kapat. Hesap yoksa da çalışır.
    pub(super) fn toggle_like(&mut self, t: &Track) {
        if self.like_ids.contains(&t.id) {
            self.likes.retain(|x| x.id != t.id);
            self.like_ids.remove(&t.id);
            local::save_likes(&self.likes);
            self.notify_with(
                t!("Beğenilerden çıkarıldı", "Removed from your likes"),
                vec![(t!("Geri al", "Undo"), NoticeAct::UndoLike(Box::new(t.clone())))],
            );
        } else if self.liked.contains(&t.id) {
            // yalnızca SoundCloud hesabında beğenilmiş: oradan kaldırılır
            self.notify_with(
                t!(
                    "Bunu SoundCloud hesabında beğenmişsin; oradan kaldırabilirsin",
                    "You liked this on your SoundCloud account; you can remove it there"
                ),
                vec![(
                    t!("SoundCloud'da aç", "Open on SoundCloud"),
                    NoticeAct::OpenWeb(t.permalink_url.clone()),
                )],
            );
            return;
        } else {
            self.likes.insert(0, t.clone());
            self.like_ids.insert(t.id);
            local::save_likes(&self.likes);
            let mut acts = Vec::new();
            if self.me.is_some() && t.is_sc() {
                acts.push((
                    t!("SoundCloud'da da beğen", "Like on SoundCloud too"),
                    NoticeAct::OpenWeb(t.permalink_url.clone()),
                ));
            }
            self.notify_with(t!("Beğenilere eklendi", "Added to your likes"), acts);
        }
        self.refresh_likes_page();
    }

    pub(super) fn refresh_likes_page(&mut self) {
        if self.page.view == View::Library && self.page.lib_tab == LibTab::Likes {
            // hesaptan gelen kısmı koru, uygulamadakileri başa koy
            let ids = &self.like_ids;
            let mut list = self.likes.clone();
            list.extend(
                self.page
                    .tracks
                    .iter()
                    .filter(|t| !ids.contains(&t.id) && self.liked.contains(&t.id))
                    .cloned(),
            );
            self.page.tracks = list;
        }
    }

    // ---------- takip

    pub(super) fn is_following(&self, id: u64) -> bool {
        self.follow_ids.contains(&id) || self.following.contains(&id)
    }

    pub(super) fn toggle_follow(&mut self, a: Artist) {
        if self.follow_ids.contains(&a.id) {
            self.follows.retain(|x| x.id != a.id);
            self.follow_ids.remove(&a.id);
            local::save_follows(&self.follows);
            self.notify(tf!("{} takipten çıktı", "Unfollowed {}", a.name), false);
        } else if self.following.contains(&a.id) {
            self.notify_with(
                tf!(
                    "{} SoundCloud hesabında takipte; oradan bırakabilirsin",
                    "You follow {} on your SoundCloud account; you can unfollow there",
                    a.name
                ),
                vec![(
                    t!("SoundCloud'da aç", "Open on SoundCloud"),
                    NoticeAct::OpenWeb(a.url),
                )],
            );
            return;
        } else {
            self.follow_ids.insert(a.id);
            self.follows.insert(0, a.clone());
            local::save_follows(&self.follows);
            let mut acts = Vec::new();
            let tube = crate::yt::is_yt(a.id);
            if self.me.is_some() && !tube {
                acts.push((
                    t!("SoundCloud'da da takip et", "Follow on SoundCloud too"),
                    NoticeAct::OpenWeb(a.url),
                ));
            }
            let text = match tube {
                true => tf!("{} takipte", "Following {}", a.name),
                false => tf!(
                    "{} takipte; yeni parçaları Akış'a düşer",
                    "Following {}; new tracks show up in your Feed",
                    a.name
                ),
            };
            self.notify_with(text, acts);
        }
        self.sync_news();
        self.refresh_follows_page();
    }

    pub(super) fn refresh_follows_page(&mut self) {
        if self.page.view != View::Library || self.page.lib_tab != LibTab::Following {
            return;
        }
        // hesaptan gelen kısmı koru, uygulamadakileri başa koy
        let mut list: Vec<Entry> = self.follows.iter().map(artist_entry).collect();
        let account = std::mem::take(&mut self.page.entries).into_iter().filter(|e| {
            let id = super::entry_id(e);
            !self.follow_ids.contains(&id) && self.following.contains(&id)
        });
        list.extend(account);
        self.page.entries = list;
    }

    // ---------- bunu önerme

    /// Öneri, radyo ve otomatik oynatmada gösterilmeyecek parça
    pub(super) fn is_blocked(&self, t: &Track) -> bool {
        self.blocked.contains(&t.id)
            || t.artist_id()
                .is_some_and(|a| self.blocked.contains(&artist_key(a)))
    }

    /// "Müstehcen sözleri gizle" açıkken görünmeyecek parça
    pub(super) fn is_hidden(&self, t: &Track) -> bool {
        self.settings.hide_explicit && t.is_explicit()
    }

    /// Öneri listesinden istenmeyenleri ayıkla
    pub(super) fn wanted(&self, mut list: Vec<Track>) -> Vec<Track> {
        list.retain(|t| !self.is_blocked(t) && !self.is_hidden(t));
        list
    }

    pub(super) fn unblock(&mut self, key: u64) {
        self.blocked.remove(&key);
        local::save_blocked(&self.blocked);
    }

    pub(super) fn block(&mut self, key: u64, name: &str) {
        self.blocked.insert(key);
        local::save_blocked(&self.blocked);
        let related = std::mem::take(&mut self.home_related);
        self.home_related = self.wanted(related);
        let news = std::mem::take(&mut self.follow_news);
        self.follow_news = self.wanted(news);
        self.notify_with(
            tf!(
                "“{}” artık önerilmeyecek",
                "“{}” won't be recommended any more",
                name
            ),
            vec![(t!("Geri al", "Undo"), NoticeAct::UndoBlock(key))],
        );
    }

    // ---------- yerel listeler

    pub(super) fn local_names(&self) -> Vec<(u64, String)> {
        self.locals.iter().map(|l| (l.id, l.name.clone())).collect()
    }

    /// "+" düğmesinin ekleyebileceği listeler
    pub(super) fn quick_names(&self) -> Vec<(u64, String)> {
        let plain = self.locals.iter().filter(|l| l.rule.is_none());
        plain.map(|l| (l.id, l.name.clone())).collect()
    }

    pub(super) fn save_locals(&mut self) {
        local::save_lists(&self.locals);
        self.index_lists();
        // sayfası açık olan liste silindiyse önceki sayfaya dön
        if !self.refresh_local_page() && !self.go_back() {
            self.go_home();
        }
    }

    /// Açık yerel liste sayfasını tazele; liste artık yoksa `false`
    pub(super) fn refresh_local_page(&mut self) -> bool {
        let Some(id) = self.page.local else { return true };
        let Some(l) = self.locals.iter().find(|l| l.id == id) else {
            return false;
        };
        let (by, down, ruled) = (l.sort, l.down, l.rule.is_some());
        self.page.title = l.name.clone();
        self.page.art = l.art_url();
        self.page.label = local_label(ruled).to_owned();
        (self.page.sort, self.page.down) = (by, down);
        self.page.tracks = self.list_tracks(id);
        true
    }

    pub(super) fn open_local(&mut self, id: u64) {
        self.refresh_rules(Some(id));
        let Some(l) = self.locals.iter().find(|l| l.id == id) else {
            return;
        };
        let mut page = super::Page::simple(View::Tracks);
        page.label = local_label(l.rule.is_some()).to_owned();
        page.title = l.name.clone();
        page.tracks = self.list_tracks(id);
        page.art = l.art_url();
        page.local = Some(id);
        (page.sort, page.down) = (l.sort, l.down);
        self.navigate(page);
    }

    /// Yeni liste; kimliğini döndürür
    pub(super) fn create_local(&mut self, name: String, tracks: Vec<Track>) -> Option<u64> {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return None;
        }
        let id = local::next_id(&self.locals);
        let mut list = LocalList {
            id,
            name: name.clone(),
            ..LocalList::default()
        };
        for t in tracks {
            local::add_track(&mut list, t);
        }
        let n = list.tracks.len();
        self.locals.push(list);
        self.save_locals();
        let msg = if n > 0 {
            tf!(
                "“{}” oluşturuldu, {} parça",
                "Created “{}” with {} tracks",
                name,
                n
            )
        } else {
            tf!("“{}” oluşturuldu", "Created “{}”", name)
        };
        self.notify_with(msg, vec![(t!("Aç", "Open"), NoticeAct::OpenList(id))]);
        Some(id)
    }

    /// Listeden çıkar; "Geri al" ile eski yerine döner
    pub(super) fn remove_from_local(&mut self, id: u64, track_id: u64) {
        let Some(l) = self.locals.iter_mut().find(|l| l.id == id) else {
            return;
        };
        let Some(at) = l.tracks.iter().position(|t| t.id == track_id) else {
            return;
        };
        let t = l.tracks.remove(at);
        let name = l.name.clone();
        self.save_locals();
        self.notify_with(
            tf!("“{}” listesinden çıkarıldı", "Removed from “{}”", name),
            vec![(
                t!("Geri al", "Undo"),
                NoticeAct::UndoRemove {
                    list: id,
                    at,
                    track: Box::new(t),
                },
            )],
        );
    }

    pub(super) fn rename_local(&mut self, id: u64, name: String) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
            l.name = name;
            self.save_locals();
        }
    }

    pub(super) fn delete_local(&mut self, id: u64) {
        let Some(at) = self.locals.iter().position(|l| l.id == id) else {
            return;
        };
        let list = self.locals.remove(at);
        let name = list.name.clone();
        self.save_locals();
        self.notify_with(
            tf!("“{}” silindi", "Deleted “{}”", name),
            vec![(
                t!("Geri al", "Undo"),
                NoticeAct::UndoDeleteList {
                    at,
                    list: Box::new(list),
                },
            )],
        );
    }

    /// Yerel listede sürükle-bırak: `from` numaralı parçayı `to` aralığına taşı
    pub(super) fn move_in_local(&mut self, id: u64, from: usize, to: usize) {
        if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
            local::move_item(&mut l.tracks, from, to);
            self.save_locals();
        }
    }

    pub(super) fn rename_dialog(&mut self, id: u64) {
        if let Some(l) = self.locals.iter().find(|l| l.id == id) {
            self.local_dialog = Some(LocalDialog::Rename {
                id,
                name: l.name.clone(),
            });
        }
    }

    // ---------- çevrimdışı

    pub(super) fn is_offline(&self, id: u64) -> bool {
        self.offline_ids.contains(&id)
    }

    /// Parçaları kalıcı olarak indirme sırasına al
    pub(super) fn pin(&mut self, tracks: Vec<Track>) {
        let mut n = 0;
        for t in tracks {
            let known = self.offline_ids.contains(&t.id) || self.pins.queue.iter().any(|x| x.id == t.id);
            if !known && t.is_playable() && !t.is_preview() && !t.is_file() {
                self.pins.queue.push_back(t);
                n += 1;
            }
        }
        if n > 0 {
            self.notify(
                tf!(
                    "{} parça çevrimdışı için indiriliyor",
                    "Saving {} tracks for offline",
                    n
                ),
                false,
            );
        }
        self.pump_pins();
    }

    pub(super) fn unpin(&mut self, id: u64) {
        crate::cache::unpin(id);
        self.offline_mb = None;
        self.offline_ids.remove(&id);
        self.offline.retain(|t| t.id != id);
        self.pins.queue.retain(|t| t.id != id);
        local::save_offline(&self.offline);
        if self.page.view == View::Library && self.page.lib_tab == LibTab::Offline {
            self.page.tracks = self.offline.clone();
        }
        self.notify(t!("Çevrimdışı kopya silindi", "Removed the offline copy"), false);
    }

    pub(super) fn pump_pins(&mut self) {
        while self.pins.busy < PIN_WORKERS {
            let Some(t) = self.pins.queue.pop_front() else {
                return;
            };
            self.pins.busy += 1;
            self.offline.insert(0, t.clone());
            self.pins.progress = Arc::new(AtomicU32::new(0));
            let (sc, progress) = (self.sc.clone(), self.pins.progress.clone());
            self.spawn(move || Msg::Pinned {
                id: t.id,
                res: crate::cache::pin(&sc, &t, &progress, &AtomicBool::new(false)),
            });
        }
    }

    pub(super) fn pinned(&mut self, id: u64, res: Result<(), String>) {
        self.pins.busy = self.pins.busy.saturating_sub(1);
        self.offline_mb = None;
        match res {
            Ok(()) => {
                self.offline_ids.insert(id);
                self.pins.done += 1;
                local::save_offline(&self.offline);
            }
            Err(e) => {
                self.offline.retain(|t| t.id != id);
                self.pins.failed += 1;
                self.notify(
                    tf!("Çevrimdışı alınamadı: {}", "Couldn't save offline: {}", e),
                    true,
                );
            }
        }
        if self.page.view == View::Library && self.page.lib_tab == LibTab::Offline {
            self.page.tracks = self.offline.clone();
        }
        self.pump_pins();
        if self.pins.busy == 0 && self.pins.queue.is_empty() {
            let (ok, bad) = (
                std::mem::take(&mut self.pins.done),
                std::mem::take(&mut self.pins.failed),
            );
            if ok > 0 && bad == 0 {
                self.notify(
                    tf!("{} parça çevrimdışı hazır", "{} tracks ready offline", ok),
                    false,
                );
            }
        }
    }

    /// Süren çevrimdışı indirme: (kalan parça, 0..1 ilerleme)
    pub(super) fn pin_status(&self) -> Option<(usize, f32)> {
        let left = self.pins.busy + self.pins.queue.len();
        (left > 0).then(|| (left, self.pins.progress.load(Relaxed) as f32 / 1000.0))
    }

    /// Yerel listenin "hep çevrimdışı" anahtarı
    pub(super) fn toggle_list_offline(&mut self, id: u64) {
        let Some(l) = self.locals.iter_mut().find(|l| l.id == id) else {
            return;
        };
        l.offline = !l.offline;
        let (on, tracks) = (l.offline, l.tracks.clone());
        self.save_locals();
        if on {
            self.pin(tracks);
        } else {
            self.notify(
                t!(
                    "Yeni parçalar artık indirilmeyecek; inenler duruyor",
                    "New tracks won't be saved any more; the saved ones stay"
                ),
                false,
            );
        }
    }

    // ---------- bildirim düğmeleri

    pub(super) fn run_notice_act(&mut self, a: NoticeAct) {
        self.notice = None;
        match a {
            NoticeAct::UndoAdd { list, track } => {
                if let Some(l) = self.locals.iter_mut().find(|l| l.id == list) {
                    l.tracks.retain(|t| t.id != track);
                    self.save_locals();
                }
            }
            NoticeAct::UndoRemove { list, at, track } => {
                if let Some(l) = self.locals.iter_mut().find(|l| l.id == list) {
                    let at = at.min(l.tracks.len());
                    l.tracks.insert(at, *track);
                    self.save_locals();
                }
            }
            NoticeAct::UndoDeleteList { at, list } => {
                let at = at.min(self.locals.len());
                self.locals.insert(at, *list);
                self.save_locals();
            }
            NoticeAct::RestoreList(l) => self.restore_list(*l),
            NoticeAct::UndoLike(t) => {
                self.like_ids.insert(t.id);
                self.likes.insert(0, *t);
                local::save_likes(&self.likes);
                self.refresh_likes_page();
            }
            NoticeAct::UndoBlock(key) => {
                self.unblock(key);
            }
            NoticeAct::UndoQueue(q, cur) => {
                self.queue = q;
                self.cur = cur;
            }
            NoticeAct::Pick(t) => self.open_picker(*t),
            NoticeAct::OpenList(id) => self.open_local(id),
            NoticeAct::OpenWeb(url) => self.open_on_soundcloud(url, t!("İşlem", "do this")),
            NoticeAct::Listen(url) => self.open_on_soundcloud(url, t!("Dinlemek", "listen")),
            NoticeAct::RestoreTheme(m) => self.restore_theme(*m),
            NoticeAct::StartOver => self.start_over(),
            NoticeAct::Resume => self.player.play(),
            NoticeAct::OpenFiles => self.open_lib_tab(LibTab::Files),
            NoticeAct::FindOther(t) => self.find_other(&t, Why::Show),
        }
    }

    /// Parçaya bağlı kişisel işlemler (Act üzerinden)
    pub(super) fn personal_act(&mut self, a: Act) {
        match a {
            Act::Like(t) => self.toggle_like(&t),
            Act::Follow(a) => self.toggle_follow(a),
            Act::Quick(t) => self.quick_add(t),
            Act::Pick(t) => self.open_picker(t),
            Act::Pin(list) => self.pin(list),
            Act::Unpin(id) => self.unpin(id),
            Act::Block(key, name) => self.block(key, &name),
            _ => {}
        }
    }
}
