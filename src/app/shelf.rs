//! Rust, app/shelf.rs, Kitaplık'taki "Dosyalarım" — bilgisayardaki klasörler ve ses dosyaları. Okumayı files.rs yapar;
//! buradaki parçalar listelere, beğenilere ve sıraya SoundCloud parçalarıyla yan yana girer.

use super::home::CARD;
use super::origin::Origin;
use super::pages::Act;
use super::widgets;
use super::{App, LibTab, Msg, NoticeAct, Page, View};
use crate::files::{self, Album, Pick, Scan};
use crate::icons::{self, Icon};
use crate::sc::Track;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// Tarama bitince yeni gelenlerle ne yapılacağı
#[derive(Clone, Default)]
pub(super) struct Added {
    /// kullanıcı bir şey ekledi: sonucu bildir
    loud: bool,
    paths: Vec<PathBuf>,
    /// bu listeye de konsun
    list: Option<u64>,
    /// hemen çalsın
    play: bool,
}

#[derive(Default)]
pub(super) struct ShelfView {
    pub shelf: files::Shelf,
    scan: Option<Arc<Scan>>,
    /// tarama sürerken gelen istek: bitince bir daha taranır
    again: bool,
    added: Added,
    albums: Rc<Vec<Album>>,
    picking: bool,
}

impl ShelfView {
    pub fn load() -> Self {
        let shelf = files::Shelf::load();
        let albums = Rc::new(shelf.albums());
        Self {
            shelf,
            albums,
            ..Self::default()
        }
    }

    /// (biten, toplam)
    fn progress(&self) -> Option<(usize, usize)> {
        let s = self.scan.as_ref()?;
        Some((s.done.load(Relaxed), s.total.load(Relaxed)))
    }

    pub fn busy(&self) -> bool {
        self.scan.is_some()
    }
}

enum Do {
    Pick(Pick),
    Forget(Option<PathBuf>),
    Rescan,
    Stop,
    Open(usize),
}

impl App {
    /// Klasör, dosya ya da ikisi birden; `list` verilirse o listeye de eklenir
    pub(super) fn add_files(&mut self, paths: Vec<PathBuf>, list: Option<u64>, play: bool) {
        for p in &paths {
            if !self.files.added.paths.contains(p) {
                self.files.added.paths.push(p.clone());
            }
        }
        self.files.added.loud = true;
        self.files.added.list = list.or(self.files.added.list);
        self.files.added.play |= play;
        if self.files.shelf.add(&paths) {
            self.files.shelf.save();
        }
        self.rescan_files();
    }

    pub(super) fn rescan_files(&mut self) {
        if self.files.busy() {
            self.files.again = true;
            return;
        }
        let live = Arc::new(Scan::default());
        self.files.scan = Some(live.clone());
        let shelf = self.files.shelf.clone();
        self.spawn(move || Msg::Files(files::scan(&shelf, &live).map(Box::new)));
    }

    pub(super) fn files_ready(&mut self, items: Option<Box<Vec<files::Item>>>) {
        let bad = self.files.scan.take().map_or(0, |s| s.bad.load(Relaxed));
        let Some(items) = items else {
            // iptal edildi: eldekiler durur
            self.files.added = Added::default();
            self.files.again = false;
            return;
        };
        // tarama sürerken kaldırılan klasörün dosyaları geri gelmesin
        let s = &mut self.files.shelf;
        let mut items = *items;
        items.retain(|i| s.loose.contains(&i.path) || s.roots.iter().any(|r| i.path.starts_with(r)));
        let old: HashSet<u64> = s.items.iter().map(|i| i.track.id).collect();
        s.items = items;
        s.tell();
        s.save();
        self.files.albums = Rc::new(s.albums());
        if std::mem::take(&mut self.files.again) {
            self.rescan_files();
        } else {
            self.files_added(&old, bad);
        }
        self.refresh_files_page();
    }

    /// Kullanıcının az önce eklediklerini bildir, istendiyse listeye koy ya da çal
    fn files_added(&mut self, old: &HashSet<u64>, bad: usize) {
        let a = std::mem::take(&mut self.files.added);
        if !a.loud {
            return;
        }
        let new: Vec<Track> = self
            .files
            .shelf
            .items
            .iter()
            .filter(|i| a.paths.iter().any(|p| i.path.starts_with(p)))
            .map(|i| i.track.clone())
            .collect();
        if new.is_empty() {
            self.notify(
                t!(
                    "Çalınabilecek bir ses dosyası bulamadım",
                    "Found no audio files that can be played"
                ),
                true,
            );
            return;
        }
        let n = new.len();
        let fresh = new.iter().filter(|t| !old.contains(&t.id)).count();
        let list = a.list.filter(|id| self.locals.iter().any(|l| l.id == *id));
        if let Some(id) = list {
            if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
                for t in &new {
                    crate::local::add_track(l, t.clone());
                }
            }
            self.save_locals();
            self.refresh_local_page();
        }
        if a.play {
            let from = Origin::named(t!("Açılan dosyalar", "Opened files"));
            self.play_list_from(new, 0, Some(from));
            return;
        }
        let msg = if list.is_some() {
            tf!("{} dosya listeye eklendi", "{} files added to the playlist", n)
        } else if fresh == 0 {
            tf!("{} dosya zaten rafında", "{} files were already here", n)
        } else {
            tf!("{} dosya eklendi", "{} files added", fresh)
        };
        let msg = if bad > 0 && fresh > 0 {
            tf!("{}, {} dosya açılamadı", "{}, {} couldn't be opened", msg, bad)
        } else {
            msg
        };
        self.notify_with(msg, vec![(t!("Dosyalarım", "My files"), NoticeAct::OpenFiles)]);
    }

    pub(super) fn refresh_files_page(&mut self) {
        if self.page.view == View::Library && self.page.lib_tab == LibTab::Files {
            self.page.tracks = self.files.shelf.tracks();
        }
    }

    /// Sistemin seçme penceresini aç (arayüz beklemez)
    pub(super) fn pick(&mut self, what: Pick) {
        if std::mem::replace(&mut self.files.picking, true) {
            return;
        }
        let owner = self.desktop.window();
        self.spawn(move || Msg::Picked(what, files::choose(what, owner)));
    }

    pub(super) fn picked(&mut self, what: Pick, res: Result<Vec<PathBuf>, String>) {
        self.files.picking = false;
        let list = match res {
            Ok(v) if v.is_empty() => return, // vazgeçildi
            Ok(v) => v,
            Err(e) => {
                self.notify(
                    tf!(
                        "Seçme penceresi açılamadı ({}). Dosyayı pencereye sürükleyebilirsin.",
                        "Couldn't open the file window ({}). You can drag the file here instead.",
                        e
                    ),
                    true,
                );
                return;
            }
        };
        match what {
            Pick::Folders | Pick::Audio => self.add_files(list, None, false),
            Pick::Cover(id) => self.set_cover(id, &list[0]),
            Pick::Font => self.use_font(&list[0].to_string_lossy()),
        }
    }

    /// Yazı tipini değiştir; boş yol sisteminki
    pub(super) fn use_font(&mut self, path: &str) {
        let ctx = self.ctx.clone();
        if self.fonts.change(&ctx, path) {
            self.settings.font = path.to_owned();
            self.save_settings();
        } else {
            self.notify(
                t!(
                    "Bu yazı tipini açamadım, eskisi kaldı",
                    "Couldn't open this font; keeping the old one"
                ),
                true,
            );
        }
    }

    /// Listenin kapağı olarak bu resmi koy
    pub(super) fn set_cover(&mut self, id: u64, path: &std::path::Path) {
        let url = std::fs::read(path).ok().and_then(|b| files::save_cover(&b));
        if url.is_none() {
            self.notify(
                t!(
                    "Bu resmi açamadım; JPG ya da PNG seç",
                    "Couldn't open this picture; choose a JPG or PNG"
                ),
                true,
            );
            return;
        }
        self.change_cover(id, url);
    }

    pub(super) fn change_cover(&mut self, id: u64, url: Option<String>) {
        if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
            l.cover = url;
            self.save_locals();
            self.refresh_local_page();
        }
    }

    pub(super) fn files_tab(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let mut run = None;
        self.files_head(ui, &mut run);
        if self.files.shelf.is_empty() {
            self.files_empty(ui, &mut run);
        } else {
            self.files_roots(ui, &mut run);
            self.files_body(ui, acts, &mut run);
        }
        match run {
            Some(Do::Pick(what)) => self.pick(what),
            Some(Do::Forget(root)) => {
                self.files.shelf.forget(root.as_deref());
                self.files.shelf.save();
                self.files.albums = Rc::new(self.files.shelf.albums());
                self.refresh_files_page();
            }
            Some(Do::Rescan) => self.rescan_files(),
            Some(Do::Stop) => {
                if let Some(s) = &self.files.scan {
                    s.cancel.store(true, Relaxed);
                }
            }
            Some(Do::Open(i)) => {
                if let Some(a) = self.files.albums.get(i).cloned() {
                    self.open_album(a);
                }
            }
            None => {}
        }
    }

    fn open_album(&mut self, a: Album) {
        let mut page = Page::simple(View::Tracks);
        page.label = if a.by.is_empty() {
            t!("Albüm", "Album").to_owned()
        } else {
            a.by
        };
        page.title = a.name;
        page.art = a.art;
        page.tracks = a.tracks;
        self.navigate(page);
    }

    fn files_head(&mut self, ui: &mut egui::Ui, run: &mut Option<Do>) {
        let p = theme::p();
        widgets::hrow(ui, 34.0, |ui| {
            let n = self.files.shelf.items.len();
            let title = match self.files.progress() {
                Some((done, total)) if total > 0 => {
                    tf!("Taranıyor… {} / {}", "Scanning… {} / {}", done, total)
                }
                Some(_) => t!("Klasörlere bakılıyor…", "Looking through your folders…").to_owned(),
                None if n == 0 => {
                    t!("Bilgisayarındaki müzikler", "Music that lives on your computer").to_owned()
                }
                None => tf!("Bilgisayarında {} parça", "{} tracks on your computer", n),
            };
            ui.label(RichText::new(title).size(15.0).color(p.secondary));
            if self.files.busy() {
                ui.spinner();
                if widgets::pill(ui, t!("Durdur", "Stop"), false).clicked() {
                    *run = Some(Do::Stop);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::accent_button(ui, t!("Klasör ekle", "Add folder")).clicked() {
                    *run = Some(Do::Pick(Pick::Folders));
                }
                if widgets::pill(ui, t!("Dosya ekle", "Add files"), false).clicked() {
                    *run = Some(Do::Pick(Pick::Audio));
                }
                if n > 0 {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.page.filter)
                            .margin(vec2(10.0, 7.0))
                            .hint_text(t!("Süz", "Filter"))
                            .desired_width(200.0),
                    );
                }
            });
        });
        ui.add_space(14.0);
    }

    /// Henüz hiçbir şey eklenmemişken: sürükleme alanı
    fn files_empty(&mut self, ui: &mut egui::Ui, run: &mut Option<Do>) {
        let p = theme::p();
        let w = ui.available_width().min(760.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
        let r = Rect::from_center_size(row.center(), vec2(w, 230.0));
        let resp = ui
            .interact(r, ui.id().with("files_drop"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let pt = ui.painter();
        pt.rect_filled(
            r,
            theme::r(4.0, 18.0),
            if resp.hovered() { p.surface } else { p.card },
        );
        let color = if resp.hovered() { p.accent } else { p.secondary };
        dashed(pt, r.shrink(10.0), egui::Stroke::new(1.5_f32, color));
        icons::paint(
            pt,
            Icon::Folder,
            Rect::from_center_size(r.center() - vec2(0.0, 48.0), vec2(40.0, 40.0)),
            color,
        );
        for (y, text, font, c) in [
            (
                8.0,
                t!("Müzik klasörünü buraya sürükle", "Drag your music folder here"),
                theme::bold(20.0),
                p.text,
            ),
            (
                38.0,
                t!(
                    "ya da tıkla, seç. MP3, FLAC, M4A, OGG, WAV ve AIFF çalar.",
                    "or click to choose one. Plays MP3, FLAC, M4A, OGG, WAV and AIFF."
                ),
                theme::regular(14.0),
                p.secondary,
            ),
            (
                62.0,
                t!(
                    "Dosyaların yerinde kalır, hiçbiri değiştirilmez ya da yüklenmez.",
                    "Your files stay where they are; nothing is changed or uploaded."
                ),
                theme::regular(13.0),
                p.faint,
            ),
        ] {
            pt.text(r.center() + vec2(0.0, y), Align2::CENTER_CENTER, text, font, c);
        }
        if resp.clicked() {
            *run = Some(Do::Pick(Pick::Folders));
        }
    }

    /// Eklenen klasörler; üstüne gelince × ile raftan kalkar
    fn files_roots(&mut self, ui: &mut egui::Ui, run: &mut Option<Do>) {
        let s = &self.files.shelf;
        let mut list: Vec<(String, String, Option<PathBuf>)> = s
            .roots
            .iter()
            .map(|r| {
                let name = r
                    .file_name()
                    .map_or_else(|| r.to_string_lossy(), |n| n.to_string_lossy());
                let text = format!("{name} · {}", s.count_in(r));
                (text, r.to_string_lossy().into_owned(), Some(r.clone()))
            })
            .collect();
        if !s.loose.is_empty() {
            let text = tf!("Tek tek eklenenler · {}", "Added one by one · {}", s.loose.len());
            list.push((text, String::new(), None));
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (i, (text, tip, root)) in list.into_iter().enumerate() {
                if root_chip(ui, i, &text, &tip) {
                    *run = Some(Do::Forget(root));
                }
            }
            if !self.files.busy() && widgets::pill(ui, t!("Yeniden tara", "Scan again"), false).clicked() {
                *run = Some(Do::Rescan);
            }
        });
        ui.add_space(20.0);
    }

    fn files_body(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>, run: &mut Option<Do>) {
        let f = self.page.filter.to_lowercase();
        let card = vec2(CARD, CARD + 50.0);
        let hit = |s: &str| f.is_empty() || s.to_lowercase().contains(&f);
        let albums = self.files.albums.clone();
        let shown: Vec<usize> = (0..albums.len())
            .filter(|i| hit(&albums[*i].name) || hit(&albums[*i].by))
            .collect();
        if !shown.is_empty() {
            self.section_head(ui, t!("Albümler", "Albums"), None);
            let mut open = None;
            self.carousel(ui, "files_albums", card, shown.len(), |s, ui, r, i| {
                if s.album_card(ui, r, &albums[shown[i]]) {
                    open = Some(shown[i]);
                }
            });
            if let Some(i) = open {
                *run = Some(Do::Open(i));
            }
        }
        // büyük raflarda her karede kopyalanmasın: süzgeç yoksa sayfanın kendi listesi ödünç alınır
        let whole = std::mem::take(&mut self.page.tracks);
        let part: Vec<Track>;
        let list = if f.is_empty() {
            &whole
        } else {
            part = whole
                .iter()
                .filter(|t| hit(t.title()) || hit(t.artist()))
                .cloned()
                .collect();
            &part
        };
        if !list.is_empty() {
            widgets::hrow(ui, 34.0, |ui| {
                let title = tf!("Parçalar ({})", "Tracks ({})", list.len());
                ui.label(
                    RichText::new(title)
                        .font(theme::bold(22.0))
                        .color(theme::p().text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::accent_button(ui, t!("Hepsini çal", "Play all")).clicked() {
                        acts.push(Act::PlayList(list.clone(), 0));
                    }
                });
            });
            ui.add_space(12.0);
            self.grid(ui, card, list.len(), |s, ui, r, i| {
                s.track_card(ui, r, list, i, acts)
            });
        } else if !self.files.busy() {
            let text = if f.is_empty() {
                t!(
                    "Bu klasörlerde ses dosyası yok.",
                    "No audio files in these folders."
                )
            } else {
                t!("Eşleşen parça yok.", "No matching tracks.")
            };
            ui.label(RichText::new(text).size(14.0).color(theme::p().secondary));
        }
        self.page.tracks = whole;
    }

    /// Parça sayfasında yorumların yerine: albüm, biçim, dosyanın yeri
    pub(super) fn file_facts(&mut self, ui: &mut egui::Ui, t: &Track, acts: &mut Vec<Act>) {
        let p = theme::p();
        let album = self
            .files
            .shelf
            .items
            .iter()
            .find(|i| i.track.id == t.id)
            .map(|i| i.album.clone())
            .unwrap_or_default();
        let path = files::path_of(t)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        for (name, value) in [
            (t!("Albüm", "Album"), album),
            (t!("Biçim", "Format"), t.transcoding_badge()),
            (t!("Dosya", "File"), path),
        ] {
            if value.is_empty() {
                continue;
            }
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(74.0, 20.0), Sense::hover());
                ui.painter().text(
                    r.left_center(),
                    Align2::LEFT_CENTER,
                    name,
                    theme::regular(13.0),
                    p.secondary,
                );
                ui.add(egui::Label::new(RichText::new(value).size(13.0).color(p.text)).wrap());
            });
            ui.add_space(4.0);
        }
        ui.add_space(8.0);
        if widgets::pill(ui, t!("Dosyanın yerini aç", "Show in folder"), false).clicked() {
            acts.push(Act::Reveal(t.clone()));
        }
    }

    /// Kapak, ad, sanatçı; tıklandıysa true
    fn album_card(&mut self, ui: &mut egui::Ui, r: Rect, a: &Album) -> bool {
        let p = theme::p();
        let art = Rect::from_min_size(r.min, vec2(r.width(), r.width()));
        let resp = ui
            .interact(r, ui.id().with(("album", &a.name, &a.by)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let tex = a.art.as_ref().and_then(|u| self.art_tex(u));
        let seed = a.name.bytes().fold(7u64, |h, b| h.wrapping_mul(131) ^ b as u64);
        widgets::art(ui, art, tex, seed, 2.0, false);
        if resp.hovered() {
            let rad = widgets::art_radius(art, 2.0);
            ui.painter()
                .rect_filled(art, rad, egui::Color32::from_black_alpha(60));
        }
        let small = tf!("{} · {} parça", "{} · {} tracks", a.by, a.tracks.len());
        for (y, text, font, c) in [
            (8.0, a.name.as_str(), theme::bold(14.0), p.text),
            (27.0, small.as_str(), theme::regular(13.0), p.secondary),
        ] {
            let g = widgets::one_line(ui, text, font, c, r.width());
            ui.painter().galley(pos2(r.left(), art.bottom() + y), g, c);
        }
        resp.clicked()
    }
}

/// Klasör etiketi; × basıldıysa true
fn root_chip(ui: &mut egui::Ui, i: usize, text: &str, tip: &str) -> bool {
    let p = theme::p();
    let g = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::regular(13.0), p.text);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 62.0, 30.0), Sense::hover());
    ui.painter().rect_filled(r, 15.0, p.surface);
    icons::paint(
        ui.painter(),
        Icon::Folder,
        Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(13.0, 13.0)),
        p.secondary,
    );
    ui.painter()
        .galley(pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, p.text);
    if !tip.is_empty() {
        resp.on_hover_text(tip);
    }
    let x = Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), vec2(22.0, 22.0));
    let xr = ui
        .interact(x, ui.id().with(("root_x", i)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t!(
            "Raftan kaldır (dosyalar silinmez)",
            "Remove from the shelf (files aren't deleted)"
        ));
    let c = if xr.hovered() { p.text } else { p.faint };
    icons::paint(ui.painter(), Icon::Close, x.shrink(7.0), c);
    xr.clicked()
}

fn dashed(p: &egui::Painter, r: Rect, s: egui::Stroke) {
    let c = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    p.extend(egui::Shape::dashed_line(&c, s, 7.0, 6.0));
}
