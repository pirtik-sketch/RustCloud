//! Rust, app/rulesui.rs, kendini yenileyen listeler — kuralı kuran pencere ve listelerin tazelenmesi (bkz. rules.rs)

use super::widgets::{self, one_line};
use super::{App, Msg};
use crate::local::{self, LocalList};
use crate::rules::{self, By, Found, Last, Length, Pool, Rule, Source};
use crate::sc::{Res, Track};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Key, Rect, RichText, Sense};
use std::collections::HashSet;

/// SoundCloud'dan bir seferde istenen en fazla şarkı bilgisi
const ASK: usize = 200;

pub(super) struct RuleEdit {
    /// düzenlenen liste; None: yenisi
    id: Option<u64>,
    name: String,
    /// adı kullanıcı yazdı: kural değişince kendiliğinden değişmesin
    named: bool,
    rule: Rule,
    /// önizleme: hangi kuralın, kaç şarkı, ilk birkaçı
    seen: Option<(Rule, usize, Vec<Track>)>,
}

#[derive(Default)]
pub(super) struct Ruled {
    pub edit: Option<RuleEdit>,
    /// dinleme kaydında olup listelerde olmayan şarkıların bilgisi
    known: Vec<Track>,
    /// istenen ya da SoundCloud'dan silinmiş olanlar
    asked: HashSet<u64>,
}

/// Hazır kurallar
fn presets() -> [(&'static str, Rule); 6] {
    let r = Rule::default;
    [
        (t!("En çok dinlediklerim", "Most played"), r()),
        (
            t!("Son 30 günün gözdeleri", "Favourites of the last 30 days"),
            Rule {
                last: Last::Within(30),
                limit: 30,
                ..r()
            },
        ),
        (
            t!("Unuttuğum beğeniler", "Likes I forgot"),
            Rule {
                from: Source::Likes,
                last: Last::NotFor(30),
                by: By::Mixed,
                ..r()
            },
        ),
        (
            t!("Hiç dinlemediklerim", "Not played yet"),
            Rule {
                from: Source::All,
                last: Last::Never,
                by: By::Added,
                ..r()
            },
        ),
        (
            t!("Son beğendiklerim", "Latest likes"),
            Rule {
                from: Source::Likes,
                by: By::Added,
                ..r()
            },
        ),
        (
            t!("Günün karışımı", "Mix of the day"),
            Rule {
                from: Source::All,
                by: By::Mixed,
                length: Length::Song,
                ..r()
            },
        ),
    ]
}

fn from_name(s: Source) -> &'static str {
    match s {
        Source::Played => t!("Dinlediklerim", "What I played"),
        Source::Likes => t!("Beğendiklerim", "My likes"),
        Source::Lists => t!("Listelerim", "My playlists"),
        Source::All => t!("Hepsi", "All of it"),
    }
}

fn last_name(l: Last) -> String {
    match l {
        Last::Any => t!("Fark etmez", "Any time").into(),
        Last::Within(n) => tf!("Son {} günde dinlediğim", "Played in the last {} days", n),
        Last::NotFor(n) => tf!("{} gündür dinlemediğim", "Not played for {} days", n),
        Last::Never => t!("Hiç dinlemediğim", "Never played").into(),
    }
}

fn length_name(l: Length) -> &'static str {
    match l {
        Length::Any => t!("Hepsi", "Any"),
        Length::Short => t!("3 dk'dan kısa", "Under 3 min"),
        Length::Song => t!("3-10 dk", "3-10 min"),
        Length::Long => t!("20 dk'dan uzun", "Over 20 min"),
    }
}

fn by_name(b: By) -> &'static str {
    match b {
        By::Plays => t!("En çok dinlenen", "Most played"),
        By::Recent => t!("En son dinlenen", "Last played"),
        By::Added => t!("En yeni eklenen", "Newest first"),
        By::Name => t!("Ada göre", "By title"),
        By::Mixed => t!("Her gün karışık", "Shuffled daily"),
    }
}

/// "Beğendiklerim · 30 gündür dinlemediğim · en çok 50"
fn rule_text(r: &Rule) -> String {
    let mut v = vec![from_name(r.from).to_owned()];
    if r.last != Last::Any {
        v.push(last_name(r.last));
    }
    if r.length != Length::Any {
        v.push(length_name(r.length).to_owned());
    }
    if !r.words.trim().is_empty() {
        v.push(format!("“{}”", r.words.trim()));
    }
    v.push(by_name(r.by).to_owned());
    v.push(tf!("en fazla {}", "up to {}", r.limit));
    v.join("  ·  ")
}

impl App {
    /// Kendini yenileyen liste mi
    pub(super) fn is_ruled(&self, id: u64) -> bool {
        self.locals.iter().any(|l| l.id == id && l.rule.is_some())
    }

    /// Kuralın tek satırlık anlatımı
    pub(super) fn rule_line(&self, id: u64) -> String {
        let l = self.locals.iter().find(|l| l.id == id);
        l.and_then(|l| l.rule.as_ref()).map(rule_text).unwrap_or_default()
    }

    pub(super) fn open_rule(&mut self, id: Option<u64>) {
        let old = id.and_then(|id| self.locals.iter().find(|l| l.id == id));
        let (name, rule) = match old {
            Some(l) => (l.name.clone(), l.rule.clone().unwrap_or_default()),
            None => (presets()[0].0.to_owned(), presets()[0].1.clone()),
        };
        self.ruled.edit = Some(RuleEdit {
            named: old.is_some(),
            id,
            name,
            rule,
            seen: None,
        });
    }

    fn find_by(&self, rule: &Rule, old: &[Track]) -> Found {
        let lists = self.locals.iter().filter(|l| l.rule.is_none());
        let pool = Pool {
            likes: &self.likes,
            lists: lists.map(|l| l.tracks.as_slice()).collect(),
            known: vec![&self.ruled.known, &self.history, &self.offline, old],
            heard: &self.tidy.heard,
        };
        let mut f = rules::run(rule, &pool, super::pages::now_unix());
        f.tracks.retain(|t| !self.is_hidden(t));
        f
    }

    /// Listeleri kurallarına göre yenile; `only`: yalnızca bu liste. Açık duran sayfa okunurken değişmez.
    pub(super) fn refresh_rules(&mut self, only: Option<u64>) {
        let ids: Vec<u64> = self
            .locals
            .iter()
            .filter(|l| l.rule.is_some())
            .map(|l| l.id)
            .filter(|id| only.map_or(self.page.local != Some(*id), |o| o == *id))
            .collect();
        let (mut ask, mut changed) = (Vec::new(), false);
        for id in ids {
            let Some(l) = self.locals.iter().find(|l| l.id == id) else {
                continue;
            };
            let Some(rule) = &l.rule else { continue };
            let found = self.find_by(rule, &l.tracks);
            ask.extend(found.missing);
            let same = found
                .tracks
                .iter()
                .map(|t| t.id)
                .eq(l.tracks.iter().map(|t| t.id));
            if same {
                continue;
            }
            changed = true;
            if l.offline {
                self.pin(found.tracks.clone());
            }
            if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
                l.tracks = found.tracks;
            }
        }
        if changed {
            self.save_locals();
        }
        self.ask_tracks(ask);
    }

    /// Bilgisi elde olmayan şarkıları iste
    fn ask_tracks(&mut self, mut ids: Vec<u64>) {
        ids.retain(|id| self.ruled.asked.insert(*id));
        ids.truncate(ASK);
        if ids.is_empty() {
            return;
        }
        let sc = self.sc.clone();
        self.spawn(move || Msg::RuleTracks(ids.clone(), sc.tracks_by_ids(&ids)));
    }

    pub(super) fn rule_tracks(&mut self, ids: Vec<u64>, res: Res<Vec<Track>>) {
        match res {
            Ok(v) => {
                self.ruled.known.extend(v);
                if let Some(e) = &mut self.ruled.edit {
                    e.seen = None;
                }
                self.refresh_rules(None);
                // yeni açılan sayfa bu bilgileri bekliyordu
                if let Some(id) = self.page.local.filter(|id| self.is_ruled(*id)) {
                    self.refresh_rules(Some(id));
                }
            }
            // internet yoktu: bir dahaki sefere yeniden sorulsun
            Err(_) => ids.iter().for_each(|id| {
                self.ruled.asked.remove(id);
            }),
        }
    }

    pub(super) fn rule_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.ruled.edit.take() else {
            return;
        };
        if e.seen.as_ref().map_or(true, |s| s.0 != e.rule) {
            let old = e.id.and_then(|id| self.locals.iter().find(|l| l.id == id));
            let f = self.find_by(&e.rule, old.map_or(&[][..], |l| l.tracks.as_slice()));
            let n = f.tracks.len() + f.missing.len();
            e.seen = Some((e.rule.clone(), n, f.tracks.into_iter().take(7).collect()));
            self.ask_tracks(f.missing);
        }
        let p = theme::p();
        let (mut open, mut save, mut plain) = (true, false, false);
        let was = e.rule.clone();
        egui::Window::new(t!("Kendini yenileyen liste", "Self-refreshing playlist"))
            .id(egui::Id::new("rule_window"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(560.0_f32.min(ctx.screen_rect().width() - 80.0));
                let text = t!(
                    "Kurala uyan şarkılar kendiliğinden girer, uymayanlar çıkar. Sen dinledikçe liste değişir.",
                    "Songs that fit the rule come in by themselves, the rest leave. It changes as you listen."
                );
                ui.label(RichText::new(text).size(13.0).color(p.secondary));
                ui.add_space(10.0);
                // alçak pencerede seçenekler kayar; önizleme ve düğmeler hep görünür
                let tall = (ctx.screen_rect().height() - 270.0).max(120.0);
                let list = egui::ScrollArea::vertical()
                    .id_salt("rule")
                    .auto_shrink([false, true])
                    .max_height(tall);
                list.show(ui, |ui| {
                if e.id.is_none() {
                    chips(ui, |ui| {
                        for (name, rule) in presets() {
                            if widgets::chip(ui, name, e.rule == rule).clicked() {
                                if !e.named {
                                    e.name = name.to_owned();
                                }
                                e.rule = rule;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.separator();
                }
                let r = &mut e.rule;
                head(ui, t!("Nereden", "From"));
                chips(ui, |ui| {
                    for s in [Source::Played, Source::Likes, Source::Lists, Source::All] {
                        if widgets::chip(ui, from_name(s), r.from == s).clicked() {
                            r.from = s;
                        }
                    }
                });
                head(ui, t!("En son ne zaman dinledin", "When you last played them"));
                chips(ui, |ui| {
                    for l in [
                        Last::Any,
                        Last::Within(7),
                        Last::Within(30),
                        Last::NotFor(30),
                        Last::NotFor(90),
                        Last::Never,
                    ] {
                        if widgets::chip(ui, &last_name(l), r.last == l).clicked() {
                            r.last = l;
                        }
                    }
                });
                head(ui, t!("Uzunluk", "Length"));
                chips(ui, |ui| {
                    for l in [Length::Any, Length::Short, Length::Song, Length::Long] {
                        if widgets::chip(ui, length_name(l), r.length == l).clicked() {
                            r.length = l;
                        }
                    }
                });
                head(ui, t!("Sıra", "Order"));
                chips(ui, |ui| {
                    for b in [By::Plays, By::Recent, By::Added, By::Name, By::Mixed] {
                        if widgets::chip(ui, by_name(b), r.by == b).clicked() {
                            r.by = b;
                        }
                    }
                });
                ui.add_space(10.0);
                widgets::hrow(ui, 34.0, |ui| {
                    ui.label(RichText::new(t!("İçinde geçsin", "Must contain")).font(theme::bold(13.0)));
                    let hint = t!("sanatçı, ad ya da tür", "artist, title or genre");
                    let edit = egui::TextEdit::singleline(&mut r.words)
                        .hint_text(hint)
                        .margin(vec2(8.0, 6.0));
                    ui.add(edit.desired_width(190.0));
                    ui.add_space(12.0);
                    ui.label(RichText::new(t!("En fazla", "At most")).font(theme::bold(13.0)));
                    for n in [25usize, 50, 100, 300] {
                        if widgets::chip(ui, &n.to_string(), r.limit == n).clicked() {
                            r.limit = n;
                        }
                    }
                });
                });
                ui.add_space(12.0);
                self.rule_preview(ui, &e);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let edit = egui::TextEdit::singleline(&mut e.name)
                        .hint_text(t!("Liste adı", "Playlist name"))
                        .margin(vec2(8.0, 7.0))
                        .desired_width(220.0);
                    if ui.add(edit).changed() {
                        e.named = true;
                    }
                    let ok = !e.name.trim().is_empty();
                    let label = match e.id {
                        Some(_) => t!("Kaydet", "Save"),
                        None => t!("Oluştur", "Create"),
                    };
                    save = ui
                        .add_enabled_ui(ok, |ui| widgets::accent_button(ui, label))
                        .inner
                        .clicked();
                    if e.id.is_some() {
                        plain = widgets::pill(ui, t!("Normal listeye çevir", "Turn into a normal playlist"), false)
                            .on_hover_text(t!(
                                "Şarkılar olduğu gibi kalır, liste artık kendini yenilemez",
                                "The songs stay as they are and the playlist stops refreshing"
                            ))
                            .clicked();
                    }
                });
            });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            open = false;
        }
        if was != e.rule {
            e.seen = None;
        }
        if save {
            self.save_rule(e);
        } else if plain {
            if let Some(l) = self.locals.iter_mut().find(|l| Some(l.id) == e.id) {
                l.rule = None;
                self.save_locals();
                self.notify(t!("Artık normal bir liste", "It's a normal playlist now"), false);
            }
        } else if open {
            self.ruled.edit = Some(e);
        }
    }

    fn rule_preview(&mut self, ui: &mut egui::Ui, e: &RuleEdit) {
        let p = theme::p();
        let Some((_, n, first)) = &e.seen else {
            ui.add_space(52.0);
            return;
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
        ui.painter().rect_filled(r, theme::r(4.0, 12.0), p.surface);
        if *n == 0 {
            let text = match (e.rule.from, e.rule.last) {
                (Source::Played, Last::Never) => t!(
                    "Dinlediklerinin içinde hiç dinlemediğin olamaz",
                    "What you played can't be something you never played"
                ),
                _ => t!(
                    "Şu an uyan şarkı yok; zamanla dolar",
                    "Nothing fits right now; it fills up over time"
                ),
            };
            let at = pos2(r.left() + 16.0, r.center().y);
            ui.painter()
                .text(at, Align2::LEFT_CENTER, text, theme::regular(13.0), p.secondary);
            return;
        }
        let mut x = r.left() + 8.0;
        for t in first {
            let art = Rect::from_min_size(pos2(x, r.top() + 8.0), vec2(36.0, 36.0));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, art, tex, t.id, 2.0, false);
            x += 41.0;
        }
        let names: Vec<&str> = first.iter().map(Track::title).collect();
        let w = r.right() - x - 18.0;
        let head = tf!("Şu an {} şarkı", "{} songs right now", n);
        let g = one_line(ui, &head, theme::bold(13.0), p.text, w);
        ui.painter().galley(pos2(x + 8.0, r.top() + 9.0), g, p.text);
        let g = one_line(ui, &names.join(", "), theme::regular(12.0), p.secondary, w);
        ui.painter().galley(pos2(x + 8.0, r.top() + 27.0), g, p.secondary);
    }

    fn save_rule(&mut self, e: RuleEdit) {
        let name = e.name.trim().to_owned();
        let id = match e.id {
            Some(id) => {
                if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
                    (l.name, l.rule) = (name, Some(e.rule));
                }
                id
            }
            None => {
                let id = local::next_id(&self.locals);
                self.locals.push(LocalList {
                    id,
                    name,
                    rule: Some(e.rule),
                    ..LocalList::default()
                });
                id
            }
        };
        self.save_locals();
        self.refresh_rules(Some(id));
        if self.page.local != Some(id) {
            self.open_local(id);
        }
    }
}

fn head(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).font(theme::bold(13.0)).color(theme::p().text));
    ui.add_space(4.0);
}

fn chips(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
        add(ui);
    });
}
