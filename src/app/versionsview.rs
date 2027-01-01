//! Rust, app/versionsview.rs, "Diğer hâlleri" — çalan ya da seçilen şarkının slowed, sped up, remix, canlı, akustik,
//! enstrümantal ve cover yüklemeleri, hâllerine göre; "Şimdi çalıyor"da sekme, sağ tık menüsünde pencere

use super::origin::Origin;
use super::pages::Act;
use super::widgets::{self, one_line};
use super::{App, Msg};
use crate::sc::{Res, Track};
use crate::theme;
use crate::versions::{self, Kind};
use eframe::egui::{self, vec2, Align2, Key, RichText};
use std::rc::Rc;

/// Hatırlanan en fazla arama
const KEPT: usize = 12;

type Groups = Vec<(Kind, Vec<Track>)>;

enum State {
    Busy,
    Found(Rc<Groups>),
    Failed(String),
}

#[derive(Default)]
pub(super) struct Versions {
    seen: Vec<(u64, State)>,
    /// penceresi açık olan şarkı
    open: Option<Track>,
    /// yalnızca bu hâli göster
    pick: Option<Kind>,
}

pub(super) fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Original => t!("Aslı", "Original"),
        Kind::Slowed => "Slowed",
        Kind::SpedUp => "Sped up",
        Kind::Remix => "Remix",
        Kind::Live => t!("Canlı", "Live"),
        Kind::Acoustic => t!("Akustik", "Acoustic"),
        Kind::Instrumental => t!("Enstrümantal", "Instrumental"),
        Kind::Cover => "Cover",
        Kind::EightD => "8D",
    }
}

impl App {
    /// Sağ tık menüsünden: pencerede göster
    pub(super) fn open_versions(&mut self, t: &Track) {
        self.versions.pick = None;
        self.versions.open = Some(t.clone());
        self.want_versions(t);
    }

    fn want_versions(&mut self, t: &Track) {
        if self.versions.seen.iter().any(|s| s.0 == t.id) {
            return;
        }
        self.versions.seen.insert(0, (t.id, State::Busy));
        self.versions.seen.truncate(KEPT);
        let (sc, t) = (self.sc.clone(), t.clone());
        self.spawn(move || Msg::Versions(t.id, versions::find(&sc, &t)));
    }

    pub(super) fn versions_ready(&mut self, id: u64, res: Res<Groups>) {
        let state = match res {
            Ok(mut g) => {
                for (_, v) in &mut g {
                    v.retain(|t| !self.is_hidden(t));
                }
                g.retain(|g| !g.1.is_empty());
                State::Found(Rc::new(g))
            }
            Err(e) => State::Failed(e),
        };
        if let Some(s) = self.versions.seen.iter_mut().find(|s| s.0 == id) {
            s.1 = state;
        }
    }

    /// Hâllerin listesi: üstte seçme düğmeleri, altında kümeler
    pub(super) fn versions_body(&mut self, ui: &mut egui::Ui, t: &Track, acts: &mut Vec<Act>) {
        self.want_versions(t);
        let p = theme::p();
        let found = match self.versions.seen.iter().find(|s| s.0 == t.id).map(|s| &s.1) {
            Some(State::Found(g)) => g.clone(),
            Some(State::Failed(e)) => {
                let e = e.clone();
                ui.label(RichText::new(e).size(14.0).color(p.secondary));
                if widgets::pill(ui, t!("Yeniden dene", "Try again"), false).clicked() {
                    self.versions.seen.retain(|s| s.0 != t.id);
                }
                return;
            }
            _ => {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    let text = t!("SoundCloud'da arıyorum…", "Searching SoundCloud…");
                    ui.label(RichText::new(text).size(13.0).color(p.secondary));
                });
                return;
            }
        };
        let pick = self.versions.pick.filter(|k| found.iter().any(|g| g.0 == *k));
        if found.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                if widgets::chip(ui, t!("Hepsi", "All"), pick.is_none()).clicked() {
                    self.versions.pick = None;
                }
                for (k, v) in found.iter() {
                    let name = format!("{} {}", kind_name(*k), v.len());
                    if widgets::chip(ui, &name, pick == Some(*k)).clicked() {
                        self.versions.pick = Some(*k);
                    }
                }
            });
            ui.add_space(10.0);
        }
        let mut mine = Vec::new();
        egui::ScrollArea::vertical()
            .id_salt(("versions", t.id, pick.map(|k| k as u8)))
            .auto_shrink(false)
            .show(ui, |ui| {
                for (k, v) in found.iter().filter(|g| pick.map_or(true, |k| k == g.0)) {
                    ui.label(RichText::new(kind_name(*k)).font(theme::bold(15.0)).color(p.text));
                    ui.add_space(4.0);
                    // aynı parça iki listede olabilir: kimlikler kümeye özel olsun
                    ui.push_id(*k as u8, |ui| {
                        for i in 0..v.len() {
                            self.side_track(ui, v, i, &mut mine);
                        }
                    });
                    ui.add_space(8.0);
                }
                if found.is_empty() {
                    let text = t!(
                        "Bu şarkının SoundCloud'da başka hâlini bulamadım.",
                        "I couldn't find other versions of this song on SoundCloud."
                    );
                    ui.label(RichText::new(text).size(14.0).color(p.secondary));
                }
                self.versions_own(ui, t, &found);
                ui.add_space(12.0);
            });
        for a in mine {
            match a {
                Act::PlayList(list, i) => {
                    let from = tf!("{}: diğer hâlleri", "{}: other versions", t.title());
                    self.play_list_from(list, i, Some(Origin::named(from)));
                }
                a => acts.push(a),
            }
        }
    }

    /// Çalan şarkının slowed ya da sped up yüklemesi yoksa: uygulama kendisi yapabilir
    fn versions_own(&mut self, ui: &mut egui::Ui, t: &Track, found: &Groups) {
        let kind = versions::kind_of(t.title());
        let lacks = |k: Kind| kind != k && !found.iter().any(|g| g.0 == k);
        let (slow, fast) = (lacks(Kind::Slowed), lacks(Kind::SpedUp));
        if !(slow || fast) || !self.is_current(t) || self.jam.active() {
            return;
        }
        let now = self.fx_preset_now();
        ui.add_space(6.0);
        let text = t!(
            "Yüklenmemiş hâlini RustCloud anında yapabilir:",
            "RustCloud can make the missing one on the fly:"
        );
        ui.label(RichText::new(text).size(13.0).color(theme::p().secondary));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (show, k, name) in [
                (slow, 1u8, t!("Yavaşlat + yankı", "Slow it + reverb")),
                (fast, 2, t!("Hızlandır", "Speed it up")),
            ] {
                if show && widgets::chip(ui, name, now == Some(k)).clicked() {
                    self.fx_preset(if now == Some(k) { 0 } else { k });
                }
            }
        });
    }

    pub(super) fn versions_window(&mut self, ctx: &egui::Context) {
        let Some(t) = self.versions.open.clone() else {
            return;
        };
        let p = theme::p();
        let screen = ctx.screen_rect().size();
        let mut open = true;
        let mut acts = Vec::new();
        egui::Window::new(t!("Şarkının diğer hâlleri", "Other versions of this song"))
            .id(egui::Id::new("versions"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .fixed_size(vec2(
                540.0_f32.min(screen.x - 80.0),
                (screen.y - 260.0).clamp(240.0, 560.0),
            ))
            .open(&mut open)
            .show(ctx, |ui| {
                let name = format!("{} — {}", t.artist(), t.title());
                let g = one_line(ui, &name, theme::bold(14.0), p.secondary, ui.available_width());
                ui.label(g);
                ui.add_space(8.0);
                self.versions_body(ui, &t, &mut acts);
            });
        if !open || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.versions.open = None;
        }
        if acts
            .iter()
            .any(|a| matches!(a, Act::OpenTrack(_) | Act::Artist(_)))
        {
            self.versions.open = None; // açılan sayfanın önünde durmasın
        }
        self.apply_acts(acts);
    }
}
