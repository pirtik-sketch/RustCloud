//! Rust, app/recap.rs, "2026 özetin" sayfası — yılın toplamı, bir numaralar, aylar; hikâye boyu paylaşım resmi.
//! Yalnızca RustCloud'un bu bilgisayarda kaydettiği dinlemelerden (stats.rs) hesaplanır.

use super::card::{self, clock_name, date_text, hours_text, month_name};
use super::pages::Act;
use super::widgets::{self, one_line};
use super::{App, Msg, Page, View};
use crate::icons::{self, Icon};
use crate::sc::{Entry, EntryKind, Track};
use crate::stats::{self, Recap};
use crate::theme;
use crate::util::{civil, thousands};
use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, Rect, RichText, Sense};
use std::rc::Rc;

/// "Listeye çevir" ve "Çal" en çok bu kadar parça alır
const TOP: usize = 50;
/// Ana sayfadaki hatırlatma için yılda en az bu kadar dinleme olmalı
const ENOUGH: u32 = 15;

#[derive(Default)]
pub(super) struct RecapView {
    pub year: i64,
    years: Vec<i64>,
    data: Option<Rc<Recap>>,
    /// paylaşım resmi: pikseller ve ekrandaki dokusu
    card: Option<(ColorImage, egui::TextureHandle)>,
    /// resim hangi (yıl, tema) için istendi
    asked: Option<(i64, u32)>,
    /// ana sayfada haber verilecek yıl
    pub ready: Option<i64>,
}

impl RecapView {
    /// Sayfadan çıkınca resmi bırak (16 MB kadar)
    pub fn drop_card(&mut self) {
        self.card = None;
        self.asked = None;
    }
}

fn this_year() -> (i64, u32) {
    let day = (super::pages::now_unix() + stats::local_offset()).div_euclid(86_400);
    let (y, m, _) = civil(day);
    (y, m)
}

impl App {
    /// Aralık ve ocakta: yılın özeti hazırsa ana sayfada göster (açılışta bir kez bakılır)
    pub(super) fn check_recap(&mut self) {
        let (y, m) = this_year();
        let year = match m {
            12 => y,
            1 => y - 1,
            _ => return,
        };
        if self.settings.recap_seen >= year {
            return;
        }
        let r = stats::recap(&stats::load(), year, stats::local_offset());
        self.recap.ready = r.filter(|r| r.sum.plays >= ENOUGH).map(|_| year);
    }

    pub(super) fn open_recap(&mut self, year: Option<i64>) {
        let plays = stats::load();
        let tz = stats::local_offset();
        let years = stats::years(&plays, tz);
        let year = year
            .or_else(|| years.first().copied())
            .unwrap_or_else(|| this_year().0);
        self.recap.data = stats::recap(&plays, year, tz).map(Rc::new);
        self.recap.years = years;
        self.recap.year = year;
        self.recap.card = None;
        self.recap.asked = None;
        if self.recap.ready.take().is_some() {
            self.settings.recap_seen = year;
            self.save_settings();
        }
        if self.page.view != View::Recap {
            self.navigate(Page::simple(View::Recap));
        }
    }

    /// Paylaşım resmini arka planda çiz (yıl ya da tema değiştiyse yeniden)
    fn want_card(&mut self) {
        let p = theme::p();
        let key = (
            self.recap.year,
            theme::rgb_u32(p.accent) ^ theme::rgb_u32(p.bg).rotate_left(7),
        );
        let Some(rc) = &self.recap.data else { return };
        if self.recap.asked == Some(key) || theme::changing() {
            return;
        }
        self.recap.asked = Some(key);
        let year = self.recap.year;
        let art = rc.sum.artists.first().and_then(|a| a.art.clone());
        let sc = self.sc.clone();
        self.spawn(move || {
            // Rc iş parçacığına geçemez: özet orada yeniden hesaplanır (dosya zaten küçük)
            let img = stats::recap(&stats::load(), year, stats::local_offset()).map(|rc| {
                let mut covers = card::Covers::new();
                if let Some(u) = art {
                    let img = sc.get_bytes(&u).ok().and_then(|b| super::decode_art(&b));
                    if let Some((img, _)) = img {
                        covers.insert(u, img);
                    }
                }
                Box::new(card::render(&rc, &p, covers))
            });
            Msg::RecapCard { year, img }
        });
    }

    pub(super) fn recap_card(&mut self, year: i64, img: Option<Box<ColorImage>>) {
        let Some(img) = img.filter(|_| year == self.recap.year) else {
            return;
        };
        let tex = self
            .ctx
            .load_texture("recap_card", (*img).clone(), egui::TextureOptions::LINEAR);
        self.recap.card = Some((*img, tex));
    }

    pub(super) fn recap_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        self.want_card();
        let sa = self.page_scroll("recap");
        let out = sa.show(ui, |ui| {
            ui.add_space(20.0);
            self.recap_head(ui);
            let Some(rc) = self.recap.data.clone() else {
                ui.add_space(30.0);
                ui.label(
                    RichText::new(t!(
                        "Henüz kayıt yok. Biraz müzik dinle, yıl özetin burada birikir.",
                        "Nothing recorded yet. Play some music and your year will add up here."
                    ))
                    .size(15.0)
                    .color(theme::p().secondary),
                );
                return;
            };
            self.recap_hero(ui, &rc);
            ui.add_space(8.0);
            ui.label(
                RichText::new(t!(
                    "Yalnızca bu bilgisayarda, RustCloud'da dinlediklerin sayılıyor.",
                    "Counts only what you played in RustCloud on this computer."
                ))
                .size(12.0)
                .color(theme::p().faint),
            );
            ui.add_space(22.0);
            let r2 = rc.clone();
            self.columns(
                ui,
                acts,
                |s, ui, acts| s.recap_main(ui, &rc, acts),
                |s, ui, _| s.recap_share(ui, &r2),
            );
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
    }

    fn recap_head(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let mut pick = None;
        widgets::hrow(ui, 40.0, |ui| {
            let title = tf!("{} özetin", "Your {}", self.recap.year);
            ui.label(RichText::new(title).font(theme::bold(28.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if self.recap.years.len() > 1 {
                    for y in self.recap.years.iter().take(5).rev() {
                        if widgets::chip(ui, &y.to_string(), *y == self.recap.year).clicked() {
                            pick = Some(*y);
                        }
                    }
                }
            });
        });
        ui.add_space(12.0);
        if let Some(y) = pick {
            self.open_recap(Some(y));
        }
    }

    fn recap_hero(&mut self, ui: &mut egui::Ui, rc: &Recap) {
        let p = theme::p();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 184.0), Sense::hover());
        let (a, b) = (p.accent, theme::mix(p.glow[1], p.accent, 0.35));
        let ink = theme::ink_on(theme::mix(a, b, 0.4));
        widgets::dgradient(ui.painter(), r, a, theme::darken(b, 0.72));
        let x = r.left() + 30.0;
        let pt = ui.painter();
        let n = thousands(rc.minutes());
        let big = pt.text(
            pos2(x, r.top() + 24.0),
            Align2::LEFT_TOP,
            n,
            theme::bold(74.0),
            ink,
        );
        pt.text(
            pos2(big.right() + 14.0, big.bottom() - 18.0),
            Align2::LEFT_BOTTOM,
            t!("dakika müzik", "minutes of music"),
            theme::bold(22.0),
            ink,
        );
        let (m, d, title, by) = &rc.first;
        let first = tf!(
            "İlk kayıt {}: {} — {}",
            "First on {}: {} — {}",
            date_text(*m, *d),
            title,
            by
        );
        let g = one_line(
            ui,
            &first,
            theme::regular(14.5),
            theme::fade(ink, 0.85),
            r.width() - 60.0,
        );
        ui.painter()
            .galley(pos2(x, r.bottom() - 44.0), g, theme::fade(ink, 0.85));
        // üç küçük gerçek
        ui.add_space(14.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 78.0), Sense::hover());
        let (bm, bd, mins) = rc.best_day;
        let facts = [
            (
                Icon::Clock,
                date_text(bm, bd),
                tf!("en dolu günün, {} dk", "your busiest day, {} min", mins),
            ),
            (
                Icon::Bolt,
                tf!("{} gün", "{} days", rc.streak),
                tf!(
                    "üst üste; toplam {} gün",
                    "in a row, {} days in total",
                    rc.active_days
                ),
            ),
            (
                Icon::Moon,
                clock_name(rc.clock()).to_owned(),
                t!("en çok bu vakitlerde", "when you listen most").to_owned(),
            ),
            (
                Icon::Person,
                thousands(rc.sum.artists.len() as u64),
                tf!("sanatçı, {} parça", "artists, {} tracks", rc.sum.tracks.len()),
            ),
        ];
        let w = (row.width() - 3.0 * 12.0) / 4.0;
        for (i, (icon, big, small)) in facts.iter().enumerate() {
            let b = Rect::from_min_size(row.min + vec2(i as f32 * (w + 12.0), 0.0), vec2(w, row.height()));
            ui.painter().rect_filled(b, theme::r(4.0, 14.0), p.card);
            icons::paint(
                ui.painter(),
                *icon,
                Rect::from_center_size(pos2(b.left() + 27.0, b.center().y), vec2(18.0, 18.0)),
                p.accent,
            );
            let tw = w - 62.0;
            let g = one_line(ui, big, theme::bold(17.0), p.text, tw);
            ui.painter()
                .galley(pos2(b.left() + 52.0, b.top() + 17.0), g, p.text);
            let g = one_line(ui, small, theme::regular(12.5), p.secondary, tw);
            ui.painter()
                .galley(pos2(b.left() + 52.0, b.top() + 42.0), g, p.secondary);
        }
    }

    fn recap_main(&mut self, ui: &mut egui::Ui, rc: &Recap, acts: &mut Vec<Act>) {
        let p = theme::p();
        self.section_head(ui, t!("Ay ay", "Month by month"), None);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
        let max = rc.months.iter().copied().max().unwrap_or(0).max(1) as f32;
        let step = r.width() / 12.0;
        for (i, m) in rc.months.iter().enumerate() {
            let col = Rect::from_min_size(pos2(r.left() + i as f32 * step, r.top()), vec2(step, r.height()));
            let h = 4.0 + (r.height() - 26.0) * *m as f32 / max;
            let b = Rect::from_min_max(
                pos2(col.left() + 5.0, r.bottom() - 20.0 - h),
                pos2(col.right() - 5.0, r.bottom() - 20.0),
            );
            let hov = ui.interact(col, ui.id().with(("month", i)), Sense::hover());
            let c = if *m == 0 {
                p.surface
            } else if hov.hovered() || *m as f32 >= max {
                p.accent
            } else {
                theme::mix(p.accent, p.bg, 0.45)
            };
            ui.painter().rect_filled(b, theme::r(2.0, 6.0), c);
            let name = month_name(i as u32 + 1);
            ui.painter().text(
                pos2(col.center().x, r.bottom()),
                Align2::CENTER_BOTTOM,
                name.chars().take(3).collect::<String>(),
                theme::regular(12.0),
                p.secondary,
            );
            hov.on_hover_text(tf!("{}: {} dk", "{}: {} min", name, thousands(*m)));
        }
        ui.add_space(28.0);

        self.section_head(ui, t!("Sanatçıların", "Your artists"), None);
        self.recap_artists(ui, rc, acts);
        ui.add_space(26.0);

        let ids: Vec<u64> = rc.sum.tracks.iter().take(TOP).map(|t| t.id).collect();
        let mut make = None;
        widgets::hrow(ui, 34.0, |ui| {
            let title = t!("Parçaların", "Your tracks");
            ui.label(RichText::new(title).font(theme::bold(22.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::accent_button(ui, t!("Hepsini çal", "Play all")).clicked() {
                    make = Some(false);
                }
                if widgets::pill(ui, t!("Listeme çevir", "Make a playlist"), false)
                    .on_hover_text(t!(
                        "Yılın en çok dinlediğin parçalarından liste yap",
                        "A playlist of the tracks you played most this year"
                    ))
                    .clicked()
                {
                    make = Some(true);
                }
            });
        });
        ui.add_space(8.0);
        if let Some(save) = make {
            self.recap_tracks(ids, save);
        }
        for (i, t) in rc.sum.tracks.iter().take(10).enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, theme::r(4.0, 10.0), p.card);
            }
            ui.painter().text(
                pos2(r.left() + 18.0, r.center().y),
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                theme::bold(15.0),
                if i < 3 { p.accent } else { p.secondary },
            );
            let art = Rect::from_min_size(pos2(r.left() + 38.0, r.center().y - 20.0), vec2(40.0, 40.0));
            let tex = t.art.as_deref().and_then(|u| self.art_tex(u));
            widgets::art(ui, art, tex, t.id, 6.0, false);
            if resp.hovered() {
                let rad = widgets::art_radius(art, 6.0);
                ui.painter().rect_filled(art, rad, Color32::from_black_alpha(120));
                icons::paint(ui.painter(), Icon::Play, art.shrink(13.0), Color32::WHITE);
            }
            let x = art.right() + 14.0;
            let w = r.right() - x - 90.0;
            let g = one_line(ui, &t.title, theme::bold(14.0), p.text, w);
            ui.painter().galley(pos2(x, r.top() + 9.0), g, p.text);
            let g = one_line(ui, &t.artist, theme::regular(12.5), p.secondary, w);
            ui.painter().galley(pos2(x, r.top() + 28.0), g, p.secondary);
            ui.painter().text(
                pos2(r.right() - 10.0, r.center().y),
                Align2::RIGHT_CENTER,
                tf!("{} kez", "{}×", t.plays),
                theme::regular(13.0),
                p.secondary,
            );
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::PlayId(t.id));
            }
        }
    }

    /// İlk beş sanatçı: birincisi büyük
    fn recap_artists(&mut self, ui: &mut egui::Ui, rc: &Recap, acts: &mut Vec<Act>) {
        let p = theme::p();
        let list = &rc.sum.artists;
        let w = ui.available_width();
        let gap = 14.0;
        let n = list.len().clamp(1, 5);
        // birincinin karesi diğerlerinin 1,5 katı
        let unit = ((w - gap * (n as f32 - 1.0)) / (n as f32 + 0.5)).min(190.0);
        let (area, _) = ui.allocate_exact_size(vec2(w, unit * 1.5 + 46.0), Sense::hover());
        let mut x = area.left();
        for (i, a) in list.iter().take(n).enumerate() {
            let side = if i == 0 { unit * 1.5 } else { unit };
            let top = area.top() + unit * 1.5 - side;
            let r = Rect::from_min_size(pos2(x, top), vec2(side, side));
            let resp = ui.interact(r, ui.id().with(("recap_a", i)), Sense::click());
            let tex = a.art.as_deref().and_then(|u| self.art_tex(u));
            if resp.hovered() {
                widgets::shadow(ui.painter(), r, 14.0, 22.0, 110);
            }
            widgets::art(ui, r, tex, i as u64 + 31, 14.0, false);
            let badge = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(26.0, 26.0));
            ui.painter().rect_filled(badge, 13.0, p.accent);
            ui.painter().text(
                badge.center(),
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                theme::bold(14.0),
                p.on_accent,
            );
            let size = if i == 0 { 16.0 } else { 14.0 };
            let g = one_line(ui, &a.name, theme::bold(size), p.text, side);
            ui.painter().galley(pos2(x, r.bottom() + 8.0), g, p.text);
            let g = one_line(ui, &hours_text(a.ms), theme::regular(12.5), p.secondary, side);
            ui.painter().galley(pos2(x, r.bottom() + 28.0), g, p.secondary);
            if let Some(id) = a.id {
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    acts.push(Act::OpenEntry(Entry {
                        kind: EntryKind::User(id),
                        title: a.name.clone(),
                        subtitle: String::new(),
                        art_url: None,
                        url: None,
                    }));
                }
            }
            x += side + gap;
        }
    }

    /// Sağ sütun: paylaşım resminin önizlemesi
    fn recap_share(&mut self, ui: &mut egui::Ui, rc: &Recap) {
        let p = theme::p();
        let w = ui.available_width();
        ui.label(
            RichText::new(t!("PAYLAŞ", "SHARE"))
                .font(theme::bold(12.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, w * 16.0 / 9.0), Sense::hover());
        match &self.recap.card {
            Some((_, tex)) => {
                widgets::shadow(ui.painter(), r, 16.0, 26.0, 110);
                egui::Image::new((tex.id(), r.size()))
                    .rounding(theme::r(4.0, 16.0))
                    .paint_at(ui, r);
            }
            None => {
                ui.painter().rect_filled(r, theme::r(4.0, 16.0), p.card);
                ui.put(
                    Rect::from_center_size(r.center(), vec2(28.0, 28.0)),
                    egui::Spinner::new(),
                );
            }
        }
        ui.add_space(12.0);
        let (mut save, mut copy) = (false, false);
        widgets::hrow(ui, 36.0, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_enabled_ui(self.recap.card.is_some(), |ui| {
                save = widgets::accent_button(ui, t!("Resmi kaydet", "Save image")).clicked();
            });
            copy = widgets::pill(ui, t!("Metni kopyala", "Copy text"), false).clicked();
        });
        ui.label(
            RichText::new(t!(
                "Hikâye boyunda (1080×1920), renkleri şimdiki temandan.",
                "Story size (1080×1920), in the colours of your current theme."
            ))
            .size(12.0)
            .color(p.secondary),
        );
        if save {
            self.save_card();
        }
        if copy {
            self.copy(recap_text(rc));
        }
    }

    fn save_card(&mut self) {
        let Some((img, _)) = &self.recap.card else { return };
        let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
        let (w, h) = (img.size[0] as u32, img.size[1] as u32);
        let mut out = std::io::Cursor::new(Vec::new());
        let done = image::write_buffer_with_format(
            &mut out,
            &bytes,
            w,
            h,
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        );
        let name = format!("RustCloud {}.png", self.recap.year);
        match done {
            Ok(()) => self.write_export(&name, out.into_inner()),
            Err(e) => self.notify(tf!("Kaydedilemedi: {}", "Couldn't save: {}", e), true),
        }
    }

    /// Yılın parçalarını SoundCloud'dan getirip çal ya da listeye çevir
    fn recap_tracks(&mut self, ids: Vec<u64>, save: bool) {
        let year = self.recap.year;
        let sc = self.sc.clone();
        self.notify(t!("Parçalar getiriliyor…", "Getting the tracks…"), false);
        self.spawn(move || Msg::RecapTracks {
            year,
            save,
            res: sc.tracks_by_ids(&ids),
        });
    }

    pub(super) fn recap_ready(&mut self, year: i64, save: bool, res: crate::sc::Res<Vec<Track>>) {
        match res {
            Ok(list) if list.is_empty() => self.notify(
                t!(
                    "Bu parçalara artık ulaşılamıyor",
                    "These tracks are no longer available"
                ),
                true,
            ),
            Ok(list) if save => {
                let name = tf!("{} favorilerim", "My top tracks of {}", year);
                if let Some(id) = self.create_local(name, list) {
                    self.open_local(id);
                }
            }
            Ok(list) => {
                self.notice = None;
                if let Some(i) = list.iter().position(Track::is_playable) {
                    self.play_list(list, i);
                }
            }
            Err(e) => self.notify(
                tf!("Parçalar getirilemedi: {}", "Couldn't get the tracks: {}", e),
                true,
            ),
        }
    }

    /// Ana sayfadaki "özetin hazır" şeridi
    pub(super) fn recap_banner(&mut self, ui: &mut egui::Ui) {
        let Some(year) = self.recap.ready else { return };
        let p = theme::p();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 78.0), Sense::click());
        let (a, b) = (
            p.accent,
            theme::darken(theme::mix(p.glow[1], p.accent, 0.35), 0.72),
        );
        widgets::dgradient(ui.painter(), r, a, b);
        let ink = theme::ink_on(theme::mix(a, b, 0.4));
        ui.painter().text(
            pos2(r.left() + 22.0, r.top() + 17.0),
            Align2::LEFT_TOP,
            tf!("{} özetin hazır", "Your {} is ready", year),
            theme::bold(21.0),
            ink,
        );
        ui.painter().text(
            pos2(r.left() + 22.0, r.top() + 46.0),
            Align2::LEFT_TOP,
            t!(
                "Yıl boyunca neler dinledin, bir bak",
                "See what you listened to all year"
            ),
            theme::regular(14.0),
            theme::fade(ink, 0.85),
        );
        icons::paint(
            ui.painter(),
            Icon::Forward,
            Rect::from_center_size(pos2(r.right() - 62.0, r.center().y), vec2(15.0, 15.0)),
            ink,
        );
        let x = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), vec2(28.0, 28.0));
        let close = ui
            .interact(x, ui.id().with("recap_x"), Sense::click())
            .on_hover_text(t!("Gizle", "Hide"));
        if close.hovered() {
            ui.painter().circle_filled(x.center(), 14.0, theme::film(ink, 40));
        }
        icons::paint(ui.painter(), Icon::Close, x.shrink(9.0), theme::fade(ink, 0.8));
        if close.clicked() {
            self.recap.ready = None;
            self.settings.recap_seen = year;
            self.save_settings();
        } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.open_recap(Some(year));
        }
        ui.add_space(24.0);
    }
}

/// Panoya kopyalanan kısa özet
fn recap_text(rc: &Recap) -> String {
    let mut s = tf!(
        "{} özetim: {} dakika müzik, {} parça, {} sanatçı",
        "My {}: {} minutes of music, {} tracks, {} artists",
        rc.year,
        thousands(rc.minutes()),
        rc.sum.tracks.len(),
        rc.sum.artists.len()
    );
    for (i, a) in rc.sum.artists.iter().take(3).enumerate() {
        s += &format!("\n{}. {} ({})", i + 1, a.name, hours_text(a.ms));
    }
    if let Some(t) = rc.sum.tracks.first() {
        s += &tf!(
            "\nEn çok dönen: {} — {}, {} kez",
            "\nOn repeat: {} — {}, {}×",
            t.title,
            t.artist,
            t.plays
        );
    }
    s
}
