//! Rust, app/listpage.rs, playlist/sanatçı/bağlantı sayfası (SoundCloud başlık bandı + parça satırları) ve arama sayfası

use super::pages::{artist_of, black_box, like_tip, small_btn, Act};
use super::quickadd::{drag_sense, DragSrc};
use super::tidy::sort_name;
use super::widgets::{self, one_line};
use super::{App, ArtKind, SearchKind};
use crate::icons::{self, Icon};
use crate::local::Sort;
use crate::sc::{Entry, EntryKind, Track};
use crate::theme;
use crate::util::{fmt_count, fmt_time};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense};

const BANNER_H: f32 = 280.0;
const ACTIONS_H: f32 = 64.0;

impl App {
    pub(super) fn list_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let row_h = if self.settings.compact {
            32.0
        } else {
            theme::r(46.0, 54.0)
        };
        let idx = self.shown_rows();
        let whole = self.page.filter.is_empty() && self.tidy.copies.is_none();
        let top_h = 16.0 + BANNER_H + ACTIONS_H;
        let more_h = self.suggestions_height();
        let total = top_h + idx.len() as f32 * row_h + if more_h > 0.0 { more_h } else { 90.0 };
        let mut near_end = false;
        let sa = self.page_scroll(("list", self.back_stack.len()));
        let out = sa.show_viewport(ui, |ui, viewport| {
            ui.set_height(total);
            let origin = ui.max_rect().min;
            let w = ui.max_rect().width();
            let banner = Rect::from_min_size(origin + vec2(0.0, 16.0), vec2(w, BANNER_H));
            if viewport.min.y < 16.0 + BANNER_H {
                match self.page.link.as_deref().is_some_and(crate::yt::is_url) {
                    true => self.tube_banner(ui, banner),
                    false => self.list_banner(ui, banner),
                }
            }
            let ar = Rect::from_min_size(pos2(origin.x, banner.bottom()), vec2(w, ACTIONS_H));
            self.list_actions(ui, ar, acts);
            let first = (((viewport.min.y - top_h) / row_h).floor().max(0.0)) as usize;
            let last = (((viewport.max.y - top_h) / row_h).ceil().max(0.0) as usize).min(idx.len());
            for (n, &i) in idx.iter().enumerate().take(last).skip(first) {
                let Some(t) = self.page.tracks.get(i).cloned() else {
                    break; // satırdaki bir düğme listeyi kısalttı
                };
                let r = Rect::from_min_size(origin + vec2(0.0, top_h + n as f32 * row_h), vec2(w, row_h));
                self.list_row(ui, r, &t, n, i, acts);
            }
            self.take_hit(&idx);
            self.copy_lines(ui, origin + vec2(0.0, top_h), w, row_h);
            if whole {
                let rows = Rect::from_min_size(origin + vec2(0.0, top_h), vec2(w, idx.len() as f32 * row_h));
                self.drop_in_list(ui, rows, row_h, idx.len());
            }
            if more_h > 0.0 {
                let top = top_h + idx.len() as f32 * row_h;
                let r = Rect::from_min_size(origin + vec2(0.0, top), vec2(w, more_h));
                self.draw_suggestions(ui, r, acts);
            }
            near_end = last + 8 >= idx.len() && whole;
            let y = top_h + idx.len() as f32 * row_h + 24.0;
            if self.searching {
                ui.put(
                    Rect::from_center_size(origin + vec2(w / 2.0, y), vec2(24.0, 24.0)),
                    egui::Spinner::new(),
                );
            } else if idx.is_empty() {
                let ruled = self.page.local.is_some_and(|id| self.is_ruled(id));
                let msg = if whole && ruled {
                    t!(
                        "Şu an kurala uyan şarkı yok; dinledikçe dolar",
                        "Nothing fits the rule right now; it fills up as you listen"
                    )
                } else if whole {
                    t!("Burada parça yok", "No tracks here")
                } else {
                    t!("Eşleşen parça yok", "No matching tracks")
                };
                ui.painter().text(
                    origin + vec2(w / 2.0, y),
                    Align2::CENTER_TOP,
                    msg,
                    theme::regular(15.0),
                    p.secondary,
                );
            }
        });
        self.page.scroll = out.state.offset.y;
        if near_end {
            self.load_more();
        }
    }

    /// Kopyalar gösterilirken kümelerin arasına çizgi
    fn copy_lines(&self, ui: &egui::Ui, at: egui::Pos2, w: f32, row_h: f32) {
        let Some(groups) = &self.tidy.copies else { return };
        let mut n = 0;
        for g in groups {
            let y = at.y + n as f32 * row_h;
            let line = egui::Stroke::new(1.0_f32, theme::p().outline);
            ui.painter().hline(at.x..=at.x + w, y, line);
            n += g.len();
        }
    }

    /// Yerel liste sayfasında satırları sürükleyerek sıralama; başka yerden gelen parça da bırakıldığı yere girer
    fn drop_in_list(&mut self, ui: &egui::Ui, rows: Rect, row_h: f32, n: usize) {
        // kendini yenileyen ya da sıralanmış listede elle taşınmaz
        let fixed = self.page.sort != Sort::Own || self.page.down;
        let own = self.page.local.filter(|id| !fixed && !self.is_ruled(*id));
        let (Some(id), Some(d)) = (own, self.drag.clone()) else {
            return;
        };
        let from = match d.src {
            DragSrc::Local(l, i) if l == id => i,
            _ => return,
        };
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return;
        };
        if !rows.expand(row_h).contains(pos) || !ui.clip_rect().contains(pos) {
            return;
        }
        let to = (((pos.y - rows.top()) / row_h).round().max(0.0) as usize).min(n);
        let y = rows.top() + to as f32 * row_h;
        ui.painter().line_segment(
            [pos2(rows.left(), y), pos2(rows.right(), y)],
            egui::Stroke::new(2.0_f32, theme::p().accent),
        );
        if !ui.input(|i| i.pointer.any_down()) {
            self.drag = None;
            if d.more.len() > 1 {
                let ids = d.more.iter().map(|t| t.id).collect();
                if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
                    crate::order::move_many(&mut l.tracks, &ids, to);
                    self.save_locals();
                }
            } else if to != from && to != from + 1 {
                self.move_in_local(id, from, to);
            }
        }
    }

    /// SoundCloud başlık bandı: renk geçişi, turuncu oynat, siyah kutulu başlık, sağda kapak
    fn list_banner(&mut self, ui: &mut egui::Ui, r: Rect) {
        let url = self
            .page
            .art
            .clone()
            .or_else(|| self.page.tracks.first().and_then(|t| t.art_url("t500x500")));
        let seed = self
            .page
            .title
            .bytes()
            .fold(5u64, |a, b| a.wrapping_mul(33).wrapping_add(b as u64));
        let tint = url
            .as_deref()
            .and_then(|u| self.art_tint(u))
            .filter(|_| self.settings.art_color)
            .unwrap_or_else(|| widgets::placeholder(seed));
        widgets::dgradient(
            ui.painter(),
            r,
            theme::darken(tint, 0.85),
            theme::darken(tint, 0.35),
        );
        let round = self.page.art_kind == ArtKind::Round;
        let art_s = r.height() - 40.0;
        let art = Rect::from_min_size(pos2(r.right() - art_s - 20.0, r.top() + 20.0), vec2(art_s, art_s));
        if !theme::p().classic {
            let rad = if round { art_s / 2.0 } else { 14.0 };
            widgets::shadow(ui.painter(), art, rad, 34.0, 120);
        }
        let covers = self
            .page
            .local
            .and_then(|id| self.locals.iter().find(|l| l.id == id))
            .map(|l| l.covers())
            .unwrap_or_default();
        match self.page.local {
            Some(id) if covers.len() == 4 => self.list_cover(ui, art, id, &covers),
            _ => {
                let tex = url.as_deref().and_then(|u| self.art_tex(u));
                widgets::art(ui, art, tex, seed, 0.0, round);
            }
        }
        // kendi listenin kapağı değiştirilebilir
        if let Some(id) = self.page.local {
            let resp = ui
                .interact(art, ui.id().with("banner_cover"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                ui.painter()
                    .rect_filled(art, widgets::art_radius(art, 0.0), Color32::from_black_alpha(120));
                let c = art.center();
                icons::paint(
                    ui.painter(),
                    Icon::Pencil,
                    Rect::from_center_size(c - vec2(0.0, 14.0), vec2(26.0, 26.0)),
                    Color32::WHITE,
                );
                ui.painter().text(
                    c + vec2(0.0, 18.0),
                    Align2::CENTER_CENTER,
                    t!("Kapağı değiştir", "Change cover"),
                    theme::bold(13.5),
                    Color32::WHITE,
                );
            }
            if resp.clicked() {
                self.pick(crate::files::Pick::Cover(id));
            }
        }

        // oynat
        let pc = pos2(r.left() + 50.0, r.top() + 50.0);
        let presp = ui.interact(
            Rect::from_center_size(pc, vec2(60.0, 60.0)),
            ui.id().with("banner_play"),
            Sense::click(),
        );
        ui.painter()
            .circle_filled(pc, if presp.hovered() { 31.0 } else { 30.0 }, theme::p().accent);
        let playing_page = self.queue_is_page() && self.is_playing();
        let icon = if playing_page { Icon::Pause } else { Icon::Play };
        icons::paint(
            ui.painter(),
            icon,
            Rect::from_center_size(
                pc + vec2(if playing_page { 0.0 } else { 3.0 }, 0.0),
                vec2(20.0, 24.0),
            ),
            theme::p().on_accent,
        );
        if presp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.play_page_all();
        }
        // başlık kutuları
        let tx = pc.x + 44.0;
        let max_w = (art.left() - tx - 30.0).max(120.0);
        let label = if self.page.label.is_empty() {
            "SoundCloud".to_owned()
        } else {
            self.page.label.clone()
        };
        black_box(
            ui,
            pos2(tx, r.top() + 22.0),
            label,
            theme::regular(15.0),
            Color32::from_gray(200),
        );
        let mut size = 26.0;
        let mut g = one_line(
            ui,
            &self.page.title,
            theme::bold(size),
            Color32::WHITE,
            max_w - 14.0,
        );
        while g.elided && size > 16.0 {
            size -= 2.0;
            g = one_line(
                ui,
                &self.page.title,
                theme::bold(size),
                Color32::WHITE,
                max_w - 14.0,
            );
        }
        let br = Rect::from_min_size(pos2(tx, r.top() + 58.0), g.size() + vec2(14.0, 10.0));
        ui.painter()
            .rect_filled(br, theme::r(0.0, 6.0), Color32::from_black_alpha(225));
        ui.painter().galley(br.min + vec2(7.0, 5.0), g, Color32::WHITE);
        // alt sol: parça sayısı ve süre
        let n = self.page.tracks.len();
        let total: u64 = self.page.tracks.iter().map(Track::duration_ms).sum();
        if n > 0 {
            let more = if self.page.more.is_some() { "+" } else { "" };
            let meta = tf!(
                "{}{} parça · {}",
                "{}{} tracks · {}",
                n,
                more,
                long_duration(total)
            );
            let g = ui
                .painter()
                .layout_no_wrap(meta, theme::regular(13.0), Color32::WHITE);
            let mr = Rect::from_min_size(
                pos2(r.left() + 20.0, r.bottom() - 20.0 - g.size().y - 10.0),
                g.size() + vec2(14.0, 10.0),
            );
            ui.painter()
                .rect_filled(mr, theme::r(0.0, 6.0), Color32::from_black_alpha(200));
            ui.painter().galley(mr.min + vec2(7.0, 5.0), g, Color32::WHITE);
        }
    }

    fn list_actions(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Act>) {
        let p = theme::p();
        let y = r.top() + 18.0;
        let mut x = r.left();
        let link = self.page.link.clone();
        let btn = |ui: &mut egui::Ui, x: &mut f32, icon: Icon, label: &str, on: bool, key: &str| {
            small_btn(ui, x, y, icon, label, on, ui.id().with(("la", key)))
        };
        let playable: Vec<Track> = self
            .page
            .tracks
            .iter()
            .filter(|t| t.is_playable())
            .cloned()
            .collect();
        if btn(
            ui,
            &mut x,
            Icon::Shuffle,
            t!("Karıştır", "Shuffle"),
            self.shuffle,
            "shuf",
        )
        .clicked()
        {
            let on = !self.shuffle;
            self.set_shuffle(on);
        }
        if btn(
            ui,
            &mut x,
            Icon::Queue,
            t!("Sıraya ekle", "Add to queue"),
            false,
            "queue",
        )
        .clicked()
        {
            self.add_many_to_queue(playable.clone());
        }
        // sıralama ve kopyalar
        let sorted = (self.page.sort, self.page.down) != (Sort::Own, false);
        let mut label = match sorted {
            true => sort_name(self.page.sort).to_owned(),
            false => t!("Sırala", "Sort").to_owned(),
        };
        if self.page.down {
            label += " ↑";
        }
        if !self.page.tracks.is_empty() {
            let b = btn(ui, &mut x, Icon::Sort, &label, sorted, "sort");
            let popup = ui.id().with("sort_menu");
            if b.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            let close = egui::PopupCloseBehavior::CloseOnClick;
            egui::popup_below_widget(ui, popup, &b, close, |ui| self.sort_menu(ui));
        }
        // dar pencerede düğmelerin yazısı süzgecin altında kalmasın
        let tight = r.width() < 1120.0;
        let short = |s: &'static str| if tight { "" } else { s };
        if let Some(lid) = self.page.local {
            let ruled = self.is_ruled(lid);
            if ruled
                && btn(ui, &mut x, Icon::Sliders, t!("Kural", "Rule"), false, "rule")
                    .on_hover_text(self.rule_line(lid))
                    .clicked()
            {
                acts.push(Act::EditRule(Some(lid)));
            }
            let offline = self
                .locals
                .iter()
                .find(|l| l.id == lid)
                .is_some_and(|l| l.offline);
            let left = self.pin_status().filter(|_| offline);
            let label = match left {
                Some((n, _)) => tf!("İniyor: {}", "Saving: {}", n),
                None => t!("Çevrimdışı", "Offline").to_owned(),
            };
            if btn(ui, &mut x, Icon::Download, &label, offline, "off")
                .on_hover_text(t!(
                    "Listeyi internetsiz çalınabilir tut; yeni eklenenler de iner",
                    "Keep the playlist playable without internet, including new additions"
                ))
                .clicked()
            {
                acts.push(Act::ListOffline(lid));
            }
            if btn(
                ui,
                &mut x,
                Icon::Pencil,
                short(t!("Yeniden adlandır", "Rename")),
                false,
                "ren",
            )
            .on_hover_text(t!("Yeniden adlandır", "Rename"))
            .clicked()
            {
                acts.push(Act::RenameLocal(lid));
            }
            if btn(
                ui,
                &mut x,
                Icon::Share,
                short(t!("Dışa aktar", "Export")),
                false,
                "exp",
            )
            .on_hover_text(t!(
                "Listeyi İndirilenler klasörüne CSV olarak yazar",
                "Writes the playlist to your Downloads folder as CSV"
            ))
            .clicked()
            {
                acts.push(Act::ExportLocal(lid));
            }
            if btn(ui, &mut x, Icon::Trash, "", false, "del")
                .on_hover_text(t!("Listeyi sil", "Delete playlist"))
                .clicked()
            {
                acts.push(Act::DeleteLocal(lid));
            }
        } else {
            // çalınamayanlar da kaydedilir: listeden sessizce eksilmesinler
            if !self.page.tracks.is_empty()
                && btn(
                    ui,
                    &mut x,
                    Icon::Plus,
                    t!("Listelerime kaydet", "Save to my playlists"),
                    false,
                    "save",
                )
                .on_hover_text(t!(
                    "Bu sayfadaki parçalarla yeni bir listen oluşur; hesap gerekmez",
                    "Makes a playlist of yours from this page; no account needed"
                ))
                .clicked()
            {
                acts.push(Act::NewLocal(self.page.tracks.clone()));
            }
            if link.is_some()
                && btn(
                    ui,
                    &mut x,
                    Icon::Share,
                    t!("Bağlantı", "Copy link"),
                    false,
                    "copy",
                )
                .on_hover_text(t!("Bağlantıyı kopyala", "Copy link"))
                .clicked()
            {
                acts.push(Act::Copy(link.clone().unwrap_or_default()));
            }
            if link.is_some()
                && btn(ui, &mut x, Icon::Forward, "", false, "open")
                    .on_hover_text(match link.as_deref().is_some_and(crate::yt::is_url) {
                        true => t!("YouTube Music'te aç", "Open on YouTube Music"),
                        false => t!("SoundCloud'da aç", "Open on SoundCloud"),
                    })
                    .clicked()
            {
                acts.push(match link {
                    Some(u) if crate::yt::is_url(&u) => Act::Url(u),
                    link => Act::Open(link, t!("Sayfayı görmek", "view the page")),
                });
            }
        }
        // süzgeç
        let fr = Rect::from_min_size(pos2(r.right() - 220.0, y - 2.0), vec2(220.0, 30.0));
        ui.painter().rect_filled(fr, theme::r(3.0, 15.0), p.surface);
        if p.classic {
            ui.painter()
                .rect_stroke(fr, 3.0, egui::Stroke::new(1.0_f32, p.outline));
        }
        icons::paint(
            ui.painter(),
            Icon::Search,
            Rect::from_center_size(pos2(fr.left() + 15.0, fr.center().y), vec2(12.0, 12.0)),
            p.secondary,
        );
        ui.put(
            Rect::from_min_max(
                pos2(fr.left() + 30.0, fr.top() + 3.0),
                pos2(fr.right() - 8.0, fr.bottom() - 3.0),
            ),
            egui::TextEdit::singleline(&mut self.page.filter)
                .frame(false)
                .vertical_align(egui::Align::Center)
                .hint_text(t!("Süz", "Filter")),
        );
        let ly = r.bottom() - 1.0;
        ui.painter().line_segment(
            [pos2(r.left(), ly), pos2(r.right(), ly)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
    }

    /// SoundCloud playlist satırı: küçük kapak, sıra no, "sanatçı – başlık", dinlenme, süre
    fn list_row(&mut self, ui: &mut egui::Ui, r: Rect, t: &Track, n: usize, i: usize, acts: &mut Vec<Act>) {
        let p = theme::p();
        let resp = ui.interact(r, ui.id().with(("lrow", i)), drag_sense(ui));
        let src = match self.page.local {
            Some(id) => DragSrc::Local(id, i),
            None => DragSrc::Other,
        };
        self.drag_source(&resp, t, src);
        let is_cur = self.is_current(t);
        let hov = ui.rect_contains_pointer(r) && self.drag.is_none();
        let (picking, sel) = (self.tidy.on(), self.tidy.sel.contains(&t.id));
        if hov || is_cur || sel {
            let fill = if hov { p.surface } else { p.card };
            let fill = if sel {
                theme::mix(fill, p.accent, 0.2)
            } else {
                fill
            };
            ui.painter().rect_filled(r, theme::r(0.0, 8.0), fill);
        }
        let cy = r.center().y;
        let compact = self.settings.compact;
        let mut x = r.left() + 6.0;
        if !compact {
            let side = theme::r(30.0, 42.0);
            let ar = Rect::from_min_size(pos2(x, cy - side / 2.0), vec2(side, side));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, ar, tex, t.id, 0.0, false);
            if hov && self.can_play(t) {
                ui.painter()
                    .rect_filled(ar, widgets::art_radius(ar, 0.0), Color32::from_black_alpha(110));
                icons::paint(
                    ui.painter(),
                    if is_cur && self.is_playing() {
                        Icon::Pause
                    } else {
                        Icon::Play
                    },
                    ar.shrink(side * 0.32),
                    Color32::WHITE,
                );
            }
            x = ar.right() + 12.0;
        }
        if picking || hov {
            // numaranın yerine seçme kutusu
            let hit = Rect::from_center_size(pos2(x + 10.0, cy), vec2(28.0, r.height().min(34.0)));
            let b = ui
                .interact(hit, ui.id().with(("lpick", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!(
                    "Seç · Ctrl ile tek tek, Shift ile aralık",
                    "Select · Ctrl for one, Shift for a range"
                ));
            let bx = Rect::from_center_size(hit.center(), vec2(17.0, 17.0));
            let rad = theme::r(2.0, 5.0);
            if sel {
                ui.painter().rect_filled(bx, rad, p.accent);
                icons::paint(ui.painter(), Icon::Check, bx.shrink(3.5), p.on_accent);
            } else if picking || b.hovered() {
                let c = if b.hovered() { p.text } else { p.faint };
                ui.painter().rect_stroke(bx, rad, egui::Stroke::new(1.5_f32, c));
            } else {
                let c = if is_cur { p.accent } else { p.secondary };
                let text = (n + 1).to_string();
                ui.painter()
                    .text(hit.center(), Align2::CENTER_CENTER, text, theme::bold(13.0), c);
            }
            if b.clicked() {
                let m = ui.input(|i| i.modifiers);
                self.tidy.hit = Some((n, egui::Modifiers { command: true, ..m }));
            }
        } else if is_cur && self.is_playing() {
            widgets::eq_bars(
                ui.painter(),
                Rect::from_center_size(pos2(x + 10.0, cy), vec2(12.0, 12.0)),
                ui.input(|i| i.time),
                p.accent,
                true,
            );
        } else {
            ui.painter().text(
                pos2(x + 10.0, cy),
                Align2::CENTER_CENTER,
                (n + 1).to_string(),
                theme::bold(13.0),
                if is_cur { p.accent } else { p.secondary },
            );
        }
        x += 30.0;
        let right_w = 210.0;
        let tw = (r.right() - x - right_w).max(60.0);
        let tc = if !self.can_play(t) {
            p.faint
        } else if is_cur {
            p.accent
        } else {
            p.text
        };
        let note = self.note_of(t).unwrap_or_default();
        // kullanıcının kendi notu, tek satırda
        let memo = self
            .note_for(t.id)
            .map(|n| format!("“{}”", n.split_whitespace().collect::<Vec<_>>().join(" ")));
        if p.classic || compact {
            if t.is_explicit() {
                x += widgets::explicit_badge(ui.painter(), pos2(x, cy));
            }
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = tw;
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            let mut add = |s: &str, size: f32, c: Color32| {
                job.append(s, 0.0, egui::TextFormat::simple(theme::regular(size), c));
            };
            add(t.artist(), 13.0, p.secondary);
            add(" – ", 13.0, p.secondary);
            add(t.title(), 13.0, tc);
            if !note.is_empty() {
                add(&format!("  · {note}"), 12.0, p.faint);
            }
            if let Some(m) = &memo {
                add(&format!("  · {m}"), 12.0, p.accent);
            }
            let g = ui.fonts(|f| f.layout_job(job));
            ui.painter().galley(pos2(x, cy - g.size().y / 2.0), g, tc);
        } else {
            // iki satır: başlık üstte, sanatçı altta (tıklanabilir)
            let mut tx = x;
            if t.is_explicit() {
                tx += widgets::explicit_badge(ui.painter(), pos2(tx, cy - 9.0));
            }
            let w = tw - (tx - x);
            widgets::sliding(ui, pos2(tx, cy - 18.0), t.title(), theme::bold(14.0), tc, w, hov);
            let sub = if note.is_empty() {
                t.artist().to_owned()
            } else {
                format!("{}  ·  {note}", t.artist())
            };
            let g = one_line(ui, &sub, theme::regular(12.5), p.secondary, tw);
            let ar = Rect::from_min_size(pos2(x, cy + 2.0), g.size());
            let a = ui
                .interact(ar, ui.id().with(("lartist", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let c = if a.hovered() { p.text } else { p.secondary };
            ui.painter().galley_with_override_text_color(ar.min, g, c);
            if a.clicked() {
                acts.push(Act::Artist(t.clone()));
            }
            let left = x + tw - ar.right() - 14.0;
            if let Some(m) = memo.filter(|_| left > 40.0) {
                let c = theme::mix(p.accent, p.secondary, 0.25);
                let g = one_line(ui, &m, theme::regular(12.5), c, left);
                let cut = g.elided;
                let mr = Rect::from_min_size(pos2(ar.right() + 12.0, ar.top()), g.size());
                ui.painter().galley(mr.min, g, c);
                if cut {
                    ui.interact(mr, ui.id().with(("lmemo", i)), Sense::hover())
                        .on_hover_text(self.note_for(t.id).unwrap_or_default());
                }
            }
        }

        // sağ taraf: süre, kalp, "+", sıra
        let dur_x = r.right() - 10.0;
        ui.painter().text(
            pos2(dur_x, cy),
            Align2::RIGHT_CENTER,
            fmt_time(t.duration_ms()),
            theme::regular(12.0),
            p.secondary,
        );
        let slot = |k: f32| Rect::from_center_size(pos2(dur_x - 58.0 - k * 30.0, cy), vec2(26.0, 26.0));
        let has = self.in_lists.contains(&t.id);
        if hov || has {
            self.add_button(ui, slot(0.0), t, ui.id().with(("ladd", i)), false);
        }
        let liked = self.is_liked(t.id);
        if hov || liked {
            let h = widgets::hit_icon(
                ui,
                slot(1.0),
                ui.id().with(("lheart", i)),
                if liked { Icon::Heart } else { Icon::HeartLine },
                if liked { p.accent } else { p.text },
                p.accent,
            )
            .on_hover_text(like_tip(liked));
            if h.clicked() {
                acts.push(Act::Like(t.clone()));
            }
        }
        if hov {
            let q = widgets::hit_icon(
                ui,
                slot(2.0),
                ui.id().with(("lqueue", i)),
                Icon::Queue,
                p.text,
                p.accent,
            )
            .on_hover_text(t!("Sıraya ekle", "Add to queue"));
            if q.clicked() {
                acts.push(Act::AddQueue(t.clone()));
            }
        } else if self.is_offline(t.id) {
            icons::paint(ui.painter(), Icon::Download, slot(2.0).shrink(7.5), p.secondary);
        } else if let Some(text) = self.row_sorted(t) {
            let at = slot(2.0).right_center();
            ui.painter()
                .text(at, Align2::RIGHT_CENTER, text, theme::regular(12.0), p.secondary);
        } else if let Some(pc) = t.playback_count.filter(|_| !liked && !has) {
            let g = ui
                .painter()
                .layout_no_wrap(fmt_count(pc), theme::regular(12.0), p.secondary);
            let gx = dur_x - 56.0 - g.size().x;
            icons::paint(
                ui.painter(),
                Icon::Play,
                Rect::from_center_size(pos2(gx - 9.0, cy), vec2(8.0, 9.0)),
                p.secondary,
            );
            ui.painter()
                .galley(pos2(gx, cy - g.size().y / 2.0), g, p.secondary);
        }
        if p.classic {
            let ly = r.bottom() - 0.5;
            ui.painter().line_segment(
                [pos2(r.left(), ly), pos2(r.right(), ly)],
                egui::Stroke::new(1.0_f32, p.outline.gamma_multiply(0.6)),
            );
        }
        let in_local = self.page.local.filter(|id| !self.is_ruled(*id));
        resp.context_menu(|ui| self.track_menu(ui, t, in_local, acts));
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            let m = ui.input(|i| i.modifiers);
            if m.command || m.shift || picking {
                self.tidy.hit = Some((n, m));
            } else {
                acts.push(Act::PlayList(self.page.tracks.clone(), i));
            }
        }
    }

    /// Dinlenmeye göre sıralıyken satırda: kaç kez ya da en son ne zaman
    fn row_sorted(&self, t: &Track) -> Option<String> {
        let h = self.tidy.heard.get(&t.id);
        match self.page.sort {
            Sort::Plays => Some(tf!("{} kez", "{}×", h.map_or(0, |h| h.plays))),
            Sort::Recent => Some(match h {
                Some(h) => super::pages::ago_text(super::pages::now_unix() - h.last),
                None => t!("hiç", "never").to_owned(),
            }),
            _ => None,
        }
    }

    // ---------- arama ----------

    pub(super) fn search_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        ui.add_space(24.0);
        ui.label(
            RichText::new(tf!(
                "“{}” için arama sonuçları",
                "Search results for “{}”",
                self.page.search_q
            ))
            .font(theme::bold(22.0))
            .color(p.text),
        );
        ui.add_space(14.0);
        let y = ui.cursor().top();
        ui.painter().line_segment(
            [pos2(ui.max_rect().left(), y), pos2(ui.max_rect().right(), y)],
            egui::Stroke::new(1.0_f32, p.outline),
        );
        ui.add_space(18.0);
        let mut switch: Option<SearchKind> = None;
        let mut near_end = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // sol süzgeç sütunu
            ui.vertical(|ui| {
                ui.set_width(200.0);
                for (kind, icon, name) in [
                    (SearchKind::Tracks, Icon::Play, t!("Parçalar", "Tracks")),
                    (SearchKind::People, Icon::Person, t!("Kişiler", "People")),
                    (
                        SearchKind::Playlists,
                        Icon::Library,
                        t!("Playlist'ler", "Playlists"),
                    ),
                ] {
                    let sel = self.page.search_kind == kind;
                    let (r, resp) = ui.allocate_exact_size(vec2(180.0, 36.0), Sense::click());
                    let rad = theme::r(3.0, 10.0);
                    if sel {
                        ui.painter().rect_filled(r, rad, p.surface_hi);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, rad, p.surface);
                    }
                    let c = if sel { p.accent } else { p.text };
                    icons::paint(
                        ui.painter(),
                        icon,
                        Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(14.0, 14.0)),
                        c,
                    );
                    ui.painter().text(
                        pos2(r.left() + 36.0, r.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        theme::bold(14.0),
                        c,
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !sel {
                        switch = Some(kind);
                    }
                    ui.add_space(4.0);
                }
            });
            ui.add_space(30.0);
            ui.vertical(|ui| {
                let sa = self.page_scroll(("search_scroll", self.page.search_kind as u8));
                let out = sa.show(ui, |ui| {
                    match self.page.search_kind {
                        SearchKind::Tracks => {
                            let list = self.page.tracks.clone();
                            for i in 0..list.len() {
                                self.sound_card(ui, &list, i, false, acts);
                                ui.add_space(26.0);
                            }
                            let (end, _) =
                                ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
                            near_end = !list.is_empty() && ui.is_rect_visible(end.expand(600.0));
                        }
                        SearchKind::People | SearchKind::Playlists => {
                            let list = self.page.entries.clone();
                            for e in &list {
                                self.search_entry_row(ui, e, acts);
                            }
                        }
                    }
                    let empty = self.page.tracks.is_empty() && self.page.entries.is_empty();
                    if self.searching {
                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| ui.spinner());
                    } else if empty {
                        ui.label(
                            RichText::new(t!("Sonuç bulunamadı.", "No results."))
                                .size(15.0)
                                .color(p.secondary),
                        );
                    }
                    ui.add_space(40.0);
                });
                self.page.scroll = out.state.offset.y;
            });
        });
        if let Some(k) = switch {
            self.switch_search(k);
        } else if near_end {
            self.load_more();
        }
    }

    fn search_entry_row(&mut self, ui: &mut egui::Ui, e: &Entry, acts: &mut Vec<Act>) {
        let p = theme::p();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 140.0), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let user = matches!(e.kind, EntryKind::User(_));
        let art = Rect::from_min_size(r.min + vec2(0.0, 6.0), vec2(120.0, 120.0));
        let tex = e
            .art_url
            .as_deref()
            .map(|u| u.replacen("-t67x67.", "-t300x300.", 1))
            .and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, super::entry_id(e), 0.0, user);
        let x = art.right() + 20.0;
        let w = r.right() - x - 120.0;
        let tc = if resp.hovered() { p.accent } else { p.text };
        ui.painter().galley(
            pos2(x, art.top() + 8.0),
            one_line(ui, &e.title, theme::bold(18.0), tc, w),
            tc,
        );
        ui.painter().galley(
            pos2(x, art.top() + 36.0),
            one_line(ui, &e.subtitle, theme::regular(13.0), p.secondary, w),
            p.secondary,
        );
        if let EntryKind::User(uid) = e.kind {
            let a = artist_of(e, uid);
            if self.follow_button(ui, pos2(x + 90.0, art.top() + 86.0), a, acts) {
                return;
            }
        }
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            acts.push(Act::OpenEntry(e.clone()));
        }
    }
}

pub(super) fn long_duration(ms: u64) -> String {
    let mins = ms / 60_000;
    if mins >= 60 {
        tf!("{} sa {} dk", "{} hr {} min", mins / 60, mins % 60)
    } else {
        tf!("{} dk", "{} min", mins)
    }
}
