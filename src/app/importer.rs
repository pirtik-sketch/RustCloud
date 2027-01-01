//! Rust, app/importer.rs, liste aktarma penceresi — bağlantı/metin/dosyadan şarkıları oku, SoundCloud'da eşleştir, emin
//! olunmayanları kullanıcıya göster, yerel listeye kaydet. Ayrıca CSV dışa aktarma ve tek dosyalık yedek.

use super::skinview::is_skin;
use super::widgets::{self, one_line};
use super::{App, Msg, View};
use crate::icons::{self, Icon};
use crate::import::{self, Match};
use crate::local::{self, Backup};
use crate::sc::Track;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

/// Okunacak dosyanın en büyük boyutu
const MAX_FILE: u64 = 20 * 1024 * 1024;

enum Stage {
    Input,
    /// bağlantı okunuyor
    Reading,
    Matching {
        total: usize,
        done: Arc<AtomicUsize>,
        cancel: Arc<AtomicBool>,
    },
    Review(Vec<Match>),
}

pub(super) struct Importer {
    input: String,
    name: String,
    err: Option<String>,
    stage: Stage,
    /// eski işlerin geç gelen sonuçlarını ayırmak için
    seq: u64,
}

impl Drop for Importer {
    fn drop(&mut self) {
        if let Stage::Matching { cancel, .. } = &self.stage {
            cancel.store(true, Relaxed);
        }
    }
}

/// CSV alanı: gerekirse tırnakla
fn csv(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// Elektronik tabloda ve başka uygulamalarda açılabilen liste dosyası (UTF-8 BOM'lu CSV)
fn tracks_csv(tracks: &[Track]) -> String {
    let mut s = String::from("\u{feff}Track Name,Artist Name(s),Duration (ms),URL\r\n");
    for t in tracks {
        s += &format!(
            "{},{},{},{}\r\n",
            csv(t.title()),
            csv(t.artist()),
            t.duration_ms(),
            csv(t.permalink_url.as_deref().unwrap_or(""))
        );
    }
    s
}

impl App {
    pub(super) fn open_importer(&mut self, input: String) {
        self.importer = Some(Importer {
            input,
            name: String::new(),
            err: None,
            stage: Stage::Input,
            seq: self.next_seq(),
        });
    }

    fn next_seq(&mut self) -> u64 {
        crate::util::next_rand(&mut self.rng)
    }

    /// Kutudaki bağlantıyı ya da metni işle
    fn import_start(&mut self) {
        let seq = self.next_seq();
        let Some(im) = &mut self.importer else { return };
        im.seq = seq;
        im.err = None;
        let input = im.input.trim().to_owned();
        if let Some(src) = import::detect(&input) {
            im.stage = Stage::Reading;
            let sc = self.sc.clone();
            self.spawn(move || Msg::ImportList {
                seq,
                res: import::fetch(&sc, &src),
            });
            return;
        }
        let items = import::parse_text(&input);
        if items.is_empty() {
            im.err = Some(
                t!(
                    "Burada şarkı bulamadım. Bağlantı yapıştır ya da her satıra “Sanatçı - Şarkı” yaz.",
                    "I couldn't find any songs here. Paste a link, or write “Artist - Song” on each line."
                )
                .into(),
            );
            return;
        }
        self.import_match(seq, String::new(), items);
    }

    fn import_match(&mut self, seq: u64, name: String, items: Vec<import::Item>) {
        let Some(im) = &mut self.importer else { return };
        if im.name.is_empty() {
            im.name = name;
        }
        let (done, cancel) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        im.stage = Stage::Matching {
            total: items.len(),
            done: done.clone(),
            cancel: cancel.clone(),
        };
        let sc = self.sc.clone();
        self.spawn(move || Msg::ImportDone {
            seq,
            found: import::run(&sc, &items, &done, &cancel),
        });
    }

    pub(super) fn import_listed(&mut self, seq: u64, res: Result<(String, Vec<import::Item>), String>) {
        let Some(im) = self.importer.as_mut().filter(|i| i.seq == seq) else {
            return;
        };
        match res {
            Ok((name, items)) => self.import_match(seq, name, items),
            Err(e) => {
                im.stage = Stage::Input;
                im.err = Some(e);
            }
        }
    }

    pub(super) fn import_found(&mut self, seq: u64, found: Vec<Match>) {
        if let Some(im) = self.importer.as_mut().filter(|i| i.seq == seq) {
            im.stage = Stage::Review(found);
        }
    }

    pub(super) fn importer_window(&mut self, ctx: &egui::Context) {
        let Some(mut im) = self.importer.take() else {
            return;
        };
        let p = theme::p();
        let mut open = true;
        let mut go = false;
        let mut save = false;
        let mut back = false;
        egui::Window::new(t!("Listeni içe aktar", "Import a playlist"))
            .id(egui::Id::new("importer"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .default_width(620.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(600.0f32.min(ctx.screen_rect().width() - 80.0));
                match &mut im.stage {
                    Stage::Input => {
                        ui.label(
                            RichText::new(t!(
                                "Herkese açık bir Spotify ya da YouTube bağlantısı yapıştır; ya da şarkıları satır satır yaz. CSV/M3U/TXT dosyasını pencereye bırakabilirsin de.",
                                "Paste a public Spotify or YouTube link, or write the songs line by line. You can also drop a CSV/M3U/TXT file on the window."
                            ))
                            .size(13.0)
                            .color(p.secondary),
                        );
                        ui.add_space(8.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut im.input)
                                .hint_text("https://open.spotify.com/playlist/…\nhttps://music.youtube.com/playlist?list=…\nTarkan - Kuzu Kuzu")
                                .desired_rows(7)
                                .margin(vec2(10.0, 8.0))
                                .desired_width(f32::INFINITY),
                        );
                        if let Some(e) = &im.err {
                            ui.add_space(6.0);
                            ui.label(RichText::new(e).size(13.0).color(egui::Color32::from_rgb(240, 120, 100)));
                        }
                        ui.add_space(10.0);
                        widgets::hrow(ui, 34.0, |ui| {
                            go = widgets::accent_button(ui, t!("Şarkıları bul", "Find the songs")).clicked()
                                && !im.input.trim().is_empty();
                            ui.label(
                                RichText::new(t!("Hesap gerekmez; şarkı adları SoundCloud'da aranır.", "No account needed; the song names are searched on SoundCloud."))
                                    .size(12.0)
                                    .color(p.secondary),
                            );
                        });
                    }
                    Stage::Reading => {
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(t!("Liste okunuyor…", "Reading the playlist…")).color(p.secondary));
                        });
                        ui.add_space(20.0);
                    }
                    Stage::Matching { total, done, .. } => {
                        let d = done.load(Relaxed);
                        let total = (*total).max(1);
                        ui.label(
                            RichText::new(tf!("SoundCloud'da aranıyor: {} / {}", "Searching SoundCloud: {} / {}", d, total))
                                .size(14.0)
                                .color(p.text),
                        );
                        ui.add_space(8.0);
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
                        ui.painter().rect_filled(r, 4.0, p.surface_hi);
                        let f = d as f32 / total as f32;
                        ui.painter().rect_filled(
                            Rect::from_min_size(r.min, vec2(r.width() * f, 8.0)),
                            4.0,
                            p.accent,
                        );
                        ui.add_space(14.0);
                        ctx.request_repaint_after(std::time::Duration::from_millis(150));
                    }
                    Stage::Review(list) => {
                        let picked = list.iter().filter(|m| m.take && m.found.is_some()).count();
                        let doubt = list.iter().filter(|m| m.found.is_some() && m.score < import::SURE).count();
                        let none = list.iter().filter(|m| m.found.is_none()).count();
                        ui.label(
                            RichText::new(tf!(
                                "{} şarkının {} tanesi eklenecek · {} emin değilim · {} bulunamadı",
                                "{} songs: {} will be added · {} unsure · {} not found",
                                list.len(),
                                picked,
                                doubt,
                                none
                            ))
                            .size(13.0)
                            .color(p.secondary),
                        );
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .id_salt("import_review")
                            .max_height((ctx.screen_rect().height() - 330.0).clamp(160.0, 420.0))
                            .auto_shrink([false, true])
                            .show_rows(ui, 46.0, list.len(), |ui, range| {
                                for i in range {
                                    self.review_row(ui, &mut list[i], i);
                                }
                            });
                        ui.add_space(10.0);
                        widgets::hrow(ui, 36.0, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut im.name)
                                    .hint_text(t!("Liste adı", "Playlist name"))
                                    .margin(vec2(10.0, 8.0))
                                    .desired_width(260.0),
                            );
                            save = widgets::accent_button(
                                ui,
                                &tf!("{} şarkıyı listeme kaydet", "Save {} songs", picked),
                            )
                            .clicked()
                                && picked > 0;
                            back = widgets::pill(ui, t!("Baştan", "Start over"), false).clicked();
                        });
                    }
                }
            });
        if save {
            if let Stage::Review(list) = &mut im.stage {
                let tracks: Vec<Track> = std::mem::take(list)
                    .into_iter()
                    .filter(|m| m.take)
                    .filter_map(|m| m.found)
                    .collect();
                let name = if im.name.trim().is_empty() {
                    t!("İçe aktarılan", "Imported").to_owned()
                } else {
                    im.name.clone()
                };
                if let Some(id) = self.create_local(name, tracks) {
                    self.open_local(id);
                }
            }
            return;
        }
        if back {
            im.stage = Stage::Input;
        }
        if open && self.importer.is_none() {
            self.importer = Some(im);
        }
        if go {
            self.import_start();
        }
    }

    /// Solda aranan, sağda bulunan; işareti kaldırınca eklenmez
    fn review_row(&mut self, ui: &mut egui::Ui, m: &mut Match, i: usize) {
        let p = theme::p();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 8.0, p.surface);
        }
        let bx = Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), vec2(18.0, 18.0));
        let ok = m.found.is_some();
        if m.take && ok {
            ui.painter().rect_filled(bx, 5.0, p.accent);
            icons::paint(ui.painter(), Icon::Check, bx.shrink(3.5), p.on_accent);
        } else {
            ui.painter().rect_stroke(
                bx,
                5.0,
                egui::Stroke::new(1.5_f32, if ok { p.secondary } else { p.outline }),
            );
        }
        let half = (r.width() - 40.0) / 2.0;
        let x = r.left() + 36.0;
        ui.painter().galley(
            pos2(x, r.top() + 6.0),
            one_line(ui, &m.item.title, theme::bold(13.0), p.text, half - 16.0),
            p.text,
        );
        ui.painter().galley(
            pos2(x, r.top() + 24.0),
            one_line(ui, &m.item.artist, theme::regular(12.0), p.secondary, half - 16.0),
            p.secondary,
        );
        let x = x + half;
        match m.found.clone() {
            Some(t) => {
                let art = Rect::from_min_size(pos2(x, r.top() + 6.0), vec2(34.0, 34.0));
                let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
                widgets::art(ui, art, tex, t.id, 0.0, false);
                let sure = m.score >= import::SURE;
                let tc = if sure {
                    p.text
                } else {
                    egui::Color32::from_rgb(240, 180, 80)
                };
                ui.painter().galley(
                    pos2(x + 44.0, r.top() + 6.0),
                    one_line(ui, t.title(), theme::bold(13.0), tc, half - 100.0),
                    tc,
                );
                ui.painter().galley(
                    pos2(x + 44.0, r.top() + 24.0),
                    one_line(ui, t.artist(), theme::regular(12.0), p.secondary, half - 100.0),
                    p.secondary,
                );
                ui.painter().text(
                    pos2(r.right() - 36.0, r.center().y),
                    Align2::RIGHT_CENTER,
                    fmt_time(t.duration_ms()),
                    theme::regular(11.0),
                    p.secondary,
                );
                // dinleyip karar ver
                let play = widgets::hit_icon(
                    ui,
                    Rect::from_center_size(pos2(r.right() - 16.0, r.center().y), vec2(26.0, 26.0)),
                    ui.id().with(("rev_play", i)),
                    Icon::Play,
                    p.secondary,
                    p.accent,
                )
                .on_hover_text(t!("Dinle", "Listen"));
                if play.clicked() {
                    self.play_list_from(vec![t], 0, None);
                } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    m.take = !m.take;
                }
            }
            None => {
                ui.painter().text(
                    pos2(x, r.center().y),
                    Align2::LEFT_CENTER,
                    t!("bulunamadı", "not found"),
                    theme::regular(13.0),
                    p.faint,
                );
            }
        }
    }

    // ---------- dosyalar

    /// Pencereye bırakılan dosyalar: yedekse geri yükle, listeyse içe aktar
    pub(super) fn take_dropped(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        // ses dosyası ya da klasör: açık listeye, liste açık değilse rafa
        let music: Vec<_> = files
            .iter()
            .filter_map(|f| f.path.clone())
            .filter(|p| p.is_dir() || crate::files::is_audio(p))
            .collect();
        let skins: Vec<_> = files
            .iter()
            .filter_map(|f| f.path.clone())
            .filter(|p| is_skin(p))
            .collect();
        for p in &skins {
            self.install_skin(p);
        }
        if !skins.is_empty() {
            return;
        }
        let list = self.page.local.filter(|_| self.page.view == View::Tracks);
        let picture = files.iter().filter_map(|f| f.path.as_ref()).next();
        if let (Some(id), Some(p)) = (list, picture.filter(|p| crate::files::is_picture(p))) {
            self.set_cover(id, p); // liste sayfasına bırakılan resim: kapağı
            return;
        }
        if !music.is_empty() {
            self.add_files(music, list, false);
            return;
        }
        let Some(f) = files.into_iter().next() else { return };
        let bytes = match (&f.bytes, &f.path) {
            (Some(b), _) => Ok(b.to_vec()),
            (None, Some(path)) => match std::fs::metadata(path) {
                Ok(m) if m.len() > MAX_FILE => Err(t!("dosya çok büyük", "the file is too large").to_owned()),
                Ok(_) => std::fs::read(path).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            },
            _ => return,
        };
        let text = match bytes {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                self.notify(tf!("Dosya okunamadı: {}", "Couldn't read the file: {}", e), true);
                return;
            }
        };
        if let Some(b) = Backup::parse(&text) {
            self.restore_backup(b);
            return;
        }
        self.open_importer(text);
        if let Some(im) = &mut self.importer {
            im.name = f
                .path
                .as_ref()
                .and_then(|p| p.file_stem())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        self.import_start();
    }

    /// Dosya sürüklenirken pencereyi kaplayan ipucu
    pub(super) fn drop_hint(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let p = theme::p();
        let r = ctx.screen_rect();
        let pt = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("drop_hint"),
        ));
        pt.rect_filled(r, 0.0, theme::fade(p.bg, 0.85));
        pt.rect_stroke(r.shrink(20.0), 16.0, egui::Stroke::new(3.0_f32, p.accent));
        pt.text(
            r.center(),
            Align2::CENTER_CENTER,
            t!(
                "Bırak: müzik dosyası ya da klasörü, liste (CSV, M3U, TXT), deri (.wsz) ya da RustCloud yedeği",
                "Drop music files or folders, a playlist (CSV, M3U, TXT), a skin (.wsz) or a RustCloud backup"
            ),
            theme::bold(22.0),
            p.text,
        );
    }

    pub(super) fn write_export(&mut self, file: &str, body: impl AsRef<[u8]>) {
        let Some(dir) = local::export_dir() else {
            self.notify(t!("Klasör bulunamadı", "Couldn't find a folder"), true);
            return;
        };
        // var olan dosyanın üstüne yazma: "ad (2).csv"
        let (stem, ext) = file.rsplit_once('.').unwrap_or((file, "txt"));
        let path = (1..1000)
            .map(|n| {
                if n == 1 {
                    dir.join(file)
                } else {
                    dir.join(format!("{stem} ({n}).{ext}"))
                }
            })
            .find(|p| !p.exists());
        let Some(path) = path else { return };
        match std::fs::write(&path, body) {
            Ok(()) => self.notify(tf!("Kaydedildi: {}", "Saved: {}", path.display()), false),
            Err(e) => self.notify(tf!("Kaydedilemedi: {}", "Couldn't save: {}", e), true),
        }
    }

    pub(super) fn export_local(&mut self, id: u64) {
        let Some(l) = self.locals.iter().find(|l| l.id == id) else {
            return;
        };
        let (name, body) = (
            format!("{}.csv", local::safe_name(&l.name)),
            tracks_csv(&l.tracks),
        );
        self.write_export(&name, body);
    }

    /// Listeler, beğeniler, takipler tek dosyada
    pub(super) fn export_backup(&mut self) {
        let mut blocked: Vec<u64> = self.blocked.iter().copied().collect();
        blocked.sort_unstable();
        let b = Backup {
            rustcloud_backup: 1,
            lists: self.locals.clone(),
            likes: self.likes.clone(),
            follows: self.follows.clone(),
            blocked,
            notes: self.book.notes.list().to_vec(),
        };
        let date = crate::util::date_of(super::pages::now_unix());
        match serde_json::to_string(&b) {
            Ok(body) => {
                let name = tf!("RustCloud yedek {}.json", "RustCloud backup {}.json", date);
                self.write_export(&name, body);
            }
            Err(e) => self.notify(e.to_string(), true),
        }
    }

    fn restore_backup(&mut self, mut b: Backup) {
        if self.book.notes.merge(std::mem::take(&mut b.notes)) > 0 {
            self.book.notes.save();
        }
        let (nl, nt, na) = b.merge(
            &mut self.locals,
            &mut self.likes,
            &mut self.follows,
            &mut self.blocked,
        );
        local::save_likes(&self.likes);
        local::save_follows(&self.follows);
        local::save_blocked(&self.blocked);
        self.save_locals();
        self.index_personal();
        self.notify(
            tf!(
                "Yedek eklendi: {} yeni liste, {} parça, {} sanatçı (hiçbir şey silinmedi)",
                "Backup added: {} new playlists, {} tracks, {} artists (nothing was removed)",
                nl,
                nt,
                na
            ),
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_csv_can_be_imported_back() {
        let t: Vec<Track> = serde_json::from_str(
            r#"[{"id":1,"title":"Aşk, \"Bitti\"","duration":1000,"user":{"id":2,"username":"A & B"},"permalink_url":"https://soundcloud.com/a/b"},
                {"id":2,"title":"Düz","duration":2000,"user":{"id":3,"username":"C"}}]"#,
        )
        .unwrap();
        let back = import::parse_text(&tracks_csv(&t));
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].title, "Aşk, \"Bitti\"");
        assert_eq!((back[0].artist.as_str(), back[0].ms), ("A & B", 1000));
    }
}
