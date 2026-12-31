//! Rust, app/otherview.rs, "Başka yüklemesi" — çalınamayan parçanın herkese açık kopyasını kendiliğinden ya da küçük
//! bir pencerede seçerek çalar. Aramayı other.rs yapar; listedeki parça değişmez, yalnızca yerine bu çalar.

use super::widgets::{self, one_line};
use super::{App, Msg, NoticeAct};
use crate::other::{self, Alts};
use crate::sc::{Res, Track};
use crate::theme;
use crate::util::{fmt_count, fmt_time};
use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense};
use std::collections::HashSet;
use std::sync::Arc;

/// Sırada bu kadar ileriye bakılır
const AHEAD: usize = 6;

pub(super) enum Why {
    /// pencerede göster
    Show,
    /// yeterince benzeyen varsa bu listede çal, yoksa pencereyi aç
    Play(Vec<Track>, usize),
    /// sırada bekliyor: benzeyen varsa sessizce yerine koy
    Ahead,
}

struct Open {
    track: Track,
    /// nereden çalınmak istendi
    from: Option<(Vec<Track>, usize)>,
    found: Option<Res<Vec<(f32, Track)>>>,
}

pub(super) struct Others {
    pub alts: Alts,
    open: Option<Open>,
    /// bu oturumda sıradayken arananlar
    tried: HashSet<u64>,
    /// aranırken başka bir şey çalınırsa sonuç onun yerine geçmesin
    seq: u64,
}

impl Others {
    pub fn load() -> Self {
        Self {
            alts: Alts::load(),
            open: None,
            tried: HashSet::new(),
            seq: 0,
        }
    }
}

enum Do {
    Use(Track),
    Forget,
    Web,
    Auto(bool),
}

impl App {
    /// Yerine çalınacak yüklemesi seçilmişse o, değilse kendisi
    pub(super) fn stand_in<'a>(&'a self, t: &'a Track) -> &'a Track {
        self.others.alts.of(t).unwrap_or(t)
    }

    pub(super) fn can_play(&self, t: &Track) -> bool {
        self.stand_in(t).is_playable()
    }

    /// Bu parça (ya da yerine geçen) şu an çalan mı
    pub(super) fn is_current(&self, t: &Track) -> bool {
        let id = self.current_id();
        id == Some(t.id) || id.is_some() && id == self.others.alts.of(t).map(|a| a.id)
    }

    /// Adın yanındaki not
    pub(super) fn note_of(&self, t: &Track) -> Option<&'static str> {
        match self.others.alts.of(t) {
            Some(_) => Some(t!("başka yüklemesinden çalar", "plays from another upload")),
            None => t.note(),
        }
    }

    /// Sıraya giren parçalardan başka yüklemesi bilinenler onunla değişir
    pub(super) fn swap_in(&self, tracks: &mut [Track]) {
        for t in tracks {
            if let Some(a) = self.others.alts.of(t) {
                *t = a.clone();
            }
        }
    }

    /// Başka bir şey çalındı: süren arama artık onun yerine geçmesin
    pub(super) fn others_moved_on(&mut self) {
        self.others.seq += 1;
    }

    pub(super) fn find_other(&mut self, t: &Track, why: Why) {
        let t = t.clone();
        if !matches!(why, Why::Ahead) {
            self.others.seq += 1;
        }
        if let Why::Show = why {
            self.others.open = Some(Open {
                track: t.clone(),
                from: None,
                found: None,
            });
        }
        // adında şarkının adından bir sözcük geçen kendi dosyaların
        let own: Vec<Track> = other::rank(&t, self.files.shelf.items.iter().map(|i| i.track.clone()))
            .into_iter()
            .map(|x| x.1)
            .collect();
        let (sc, seq) = (self.sc.clone(), self.others.seq);
        self.spawn(move || Msg::Other {
            seq,
            res: other::find(&sc, &t, own),
            track: Box::new(t),
            why,
        });
    }

    pub(super) fn other_found(&mut self, seq: u64, track: Track, why: Why, res: Res<Vec<(f32, Track)>>) {
        let best = res
            .as_ref()
            .ok()
            .and_then(|l| l.first())
            .filter(|b| b.0 >= other::SURE)
            .map(|b| b.1.clone());
        match (why, best) {
            (Why::Ahead, Some(a)) => {
                self.others.alts.set(track.id, a.clone());
                self.others.alts.save();
                let after = self.cur.map_or(0, |c| c + 1);
                let at = self.queue.iter().skip(after).position(|t| t.id == track.id);
                if let Some(i) = at {
                    Arc::make_mut(&mut self.queue)[after + i] = a;
                    self.plan_reset = true;
                }
            }
            (Why::Ahead, None) => {}
            (Why::Show, _) => {
                if let Some(o) = self.others.open.as_mut().filter(|o| o.track.id == track.id) {
                    o.found = Some(res);
                }
            }
            // bu arada başka bir şey çalındı
            _ if seq != self.others.seq => {}
            (Why::Play(list, i), Some(a)) => {
                self.others.alts.set(track.id, a.clone());
                self.others.alts.save();
                self.play_list(list, i);
                self.notify_with(
                    tf!(
                        "Bunu {} yüklemiş, oradan çalıyorum",
                        "Playing the copy uploaded by {}",
                        a.artist()
                    ),
                    vec![(
                        t!("Başkasını seç", "Pick another"),
                        NoticeAct::FindOther(Box::new(track)),
                    )],
                );
            }
            (Why::Play(list, i), None) => {
                self.notice = None;
                self.others.open = Some(Open {
                    track,
                    from: Some((list, i)),
                    found: Some(res),
                });
            }
        }
    }

    /// Çalınmak istenen parça çalınamıyor: açık yüklemesini ara, bulunca çal
    pub(super) fn play_other(&mut self, tracks: Vec<Track>, i: usize) {
        let Some(t) = tracks.get(i).cloned() else { return };
        self.notify(
            t!(
                "SoundCloud bunu yalnızca kendi sitesinde çalıyor; açık bir yüklemesini arıyorum…",
                "SoundCloud only plays this on its own site; looking for an open upload…"
            ),
            false,
        );
        self.find_other(&t, Why::Play(tracks, i));
    }

    /// Sıradaki birkaç çalınamayan parçanın yüklemesini önceden bul
    pub(super) fn look_ahead(&mut self) {
        if !self.settings.auto_other || self.jam.is_guest() {
            return;
        }
        let after = self.cur.map_or(0, |c| c + 1);
        let list: Vec<Track> = self
            .queue
            .iter()
            .skip(after)
            .take(AHEAD)
            .filter(|t| !self.can_play(t) && !self.others.tried.contains(&t.id))
            .cloned()
            .collect();
        for t in list {
            self.others.tried.insert(t.id);
            self.find_other(&t, Why::Ahead);
        }
    }

    pub(super) fn other_window(&mut self, ctx: &egui::Context) {
        let Some(o) = self.others.open.take() else { return };
        let p = theme::p();
        let mut open = true;
        let mut run = None;
        let chosen = self.others.alts.of(&o.track).map(|t| t.id);
        egui::Window::new(t!("Başka yüklemesi", "Another upload"))
            .id(egui::Id::new("other_upload"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(560.0f32.min(ctx.screen_rect().width() - 80.0));
                let name = format!("{} — {}", o.track.artist(), o.track.title());
                let g = one_line(ui, &name, theme::bold(15.0), p.text, ui.available_width());
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, p.text);
                ui.label(
                    RichText::new(t!(
                        "SoundCloud'da herkese açık yüklemeleri ve kendi dosyaların. Seçtiğin hatırlanır, listelerindeki parça değişmez.",
                        "Open uploads on SoundCloud and your own files. Your pick is remembered; the track in your playlists stays as it is."
                    ))
                    .size(12.5)
                    .color(p.secondary),
                );
                ui.add_space(12.0);
                match &o.found {
                    None => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(18.0);
                            ui.spinner();
                            ui.add_space(18.0);
                        });
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(tf!("Aranamadı: {}", "Couldn't search: {}", e)).color(p.secondary));
                    }
                    Some(Ok(l)) if l.is_empty() => {
                        ui.label(
                            RichText::new(t!(
                                "Benzeyen açık bir yükleme bulamadım.",
                                "Couldn't find an open upload that matches."
                            ))
                            .color(p.secondary),
                        );
                    }
                    Some(Ok(l)) => {
                        egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                            for (s, t) in l {
                                if self.other_row(ui, *s, t, chosen == Some(t.id)) {
                                    run = Some(Do::Use(t.clone()));
                                }
                            }
                        });
                    }
                }
                ui.add_space(12.0);
                widgets::hrow(ui, 32.0, |ui| {
                    let mut auto = self.settings.auto_other;
                    if widgets::toggle(ui, &mut auto).changed() {
                        run = Some(Do::Auto(auto));
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t!("Bundan sonra kendiliğinden bul", "Find it automatically from now on"))
                            .size(13.0)
                            .color(p.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if o.track.permalink_url.is_some()
                            && widgets::pill(ui, t!("SoundCloud'da aç", "Open on SoundCloud"), false).clicked()
                        {
                            run = Some(Do::Web);
                        }
                        if chosen.is_some() && widgets::pill(ui, t!("Seçimi unut", "Forget my pick"), false).clicked() {
                            run = Some(Do::Forget);
                        }
                    });
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        match run {
            Some(Do::Use(t)) => {
                self.use_other(o, t);
                return;
            }
            Some(Do::Forget) => {
                self.others.alts.forget(o.track.id);
                self.others.alts.save();
            }
            Some(Do::Web) => {
                self.open_on_soundcloud(o.track.permalink_url.clone(), t!("Dinlemek", "listen"));
                return;
            }
            Some(Do::Auto(on)) => {
                self.settings.auto_other = on;
                self.save_settings();
            }
            None => {}
        }
        if open {
            self.others.open = Some(o);
        }
    }

    /// Seçileni hatırla ve çal; parça zaten sıradaysa sıra bozulmaz
    fn use_other(&mut self, o: Open, t: Track) {
        let old = self.others.alts.of(&o.track).map(|t| t.id);
        self.others.alts.set(o.track.id, t.clone());
        self.others.alts.save();
        let mine = |x: &Track| x.id == o.track.id || Some(x.id) == old;
        if let Some((list, i)) = o.from {
            self.play_list(list, i);
        } else if self.current_id() == Some(t.id) {
            self.player.play();
        } else if let Some(i) = self.queue.iter().position(mine) {
            Arc::make_mut(&mut self.queue)[i] = t;
            self.start(i);
        } else {
            self.play_list_from(vec![o.track], 0, None);
        }
    }

    /// Bir aday; "Bunu çal"a basıldıysa true
    fn other_row(&mut self, ui: &mut egui::Ui, score: f32, t: &Track, chosen: bool) -> bool {
        let p = theme::p();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        let hov = ui.rect_contains_pointer(r);
        if hov || chosen {
            ui.painter()
                .rect_filled(r, theme::r(2.0, 10.0), if hov { p.surface } else { p.card });
        }
        let art = Rect::from_min_size(r.min + vec2(8.0, 7.0), vec2(44.0, 44.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 2.0, false);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("other", t.id))
                .max_rect(r.shrink2(vec2(12.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let label = if chosen {
            t!("Seçili, çal", "Chosen, play")
        } else {
            t!("Bunu çal", "Play this")
        };
        let go = widgets::accent_button(&mut child, label).clicked();
        child.add_space(6.0);
        child.label(
            RichText::new(tf!("%{:.0}", "{:.0}%", score * 100.0))
                .font(theme::bold(13.0))
                .color(if score >= other::SURE {
                    p.accent
                } else {
                    p.secondary
                }),
        );
        let right = child.min_rect().left();
        let x = art.right() + 12.0;
        let w = (right - x - 12.0).max(60.0);
        let mut small = vec![t.artist().to_owned(), fmt_time(t.duration_ms())];
        if t.is_file() {
            small.push(t!("senin dosyan", "your own file").to_owned());
        } else if let Some(n) = t.playback_count {
            small.push(tf!("{} dinlenme", "{} plays", fmt_count(n)));
        }
        let small = small.join(" · ");
        for (y, text, font, c) in [
            (11.0, t.title(), theme::bold(13.5), p.text),
            (31.0, small.as_str(), theme::regular(12.5), p.secondary),
        ] {
            let g = one_line(ui, text, font, c, w);
            ui.painter().galley(pos2(x, r.top() + y), g, c);
        }
        go
    }
}
