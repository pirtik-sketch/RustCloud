//! Rust, app/quiz.rs, şarkı bilmece — beğendiğin (ya da listendeki) şarkılardan birinin 1 saniyesi çalar; bilemezsen
//! biraz daha uzar. Dört şık, on soru, seri ve rekor. Yalnızca sorulan bölümün sesi indirilir (highlight.rs).

use super::pages::Act;
use super::widgets::{self, one_line};
use super::{App, Msg, Page, View};
use crate::highlight::{self, Highlight};
use crate::icons::{self, Icon};
use crate::sc::{Res, Track};
use crate::theme;
use crate::util::next_rand;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Modifiers, Rect, RichText, Sense, Stroke};
use std::sync::atomic::AtomicBool;

/// Her denemede kaç saniye çalar ve bilince kaç puan
const STEPS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, highlight::LEN];
const POINTS: [u32; 5] = [100, 80, 60, 40, 20];
const ROUNDS: usize = 10;
/// Sorulacak şarkının süresi, ms: kısa sesler ve uzun setler sorulmaz
const LENGTH: std::ops::Range<u64> = 45_000..15 * 60_000;
const GREEN: Color32 = Color32::from_rgb(48, 178, 92);
const RED: Color32 = Color32::from_rgb(214, 64, 58);

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Source {
    #[default]
    Likes,
    History,
    Files,
    List(u64),
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Stage {
    #[default]
    Setup,
    Asking,
    Over,
}

#[derive(Default)]
pub(super) struct Quiz {
    stage: Stage,
    source: Source,
    /// en bilinen yeri yerine başı çalsın
    intro: bool,
    game: Game,
    /// her oyunda artar: eski oyundan geç gelen sesler atılır
    seq: u64,
    /// sayfa açık mıydı ve bilmece başlarken müzik çalıyor muydu
    here: bool,
    resume: bool,
    /// bu oyunda rekor kırıldı
    record: bool,
}

struct Round {
    track: Track,
    options: Vec<Track>,
    clip: Option<Highlight>,
    asked: bool,
    failed: bool,
    /// kaçıncı uzunluk (STEPS)
    step: usize,
    /// elenen şıklar
    wrong: Vec<usize>,
    /// sonuç: Some(bildi mi)
    done: Option<bool>,
    /// en az bir kez dinlendi
    heard: bool,
}

#[derive(Default)]
struct Game {
    rounds: Vec<Round>,
    /// sesi alınamayan sorunun yerine geçecekler
    spare: Vec<Track>,
    /// şıklar için bütün şarkılar
    pool: Vec<Track>,
    at: usize,
    score: u32,
    streak: u32,
    best_streak: u32,
}

/// Aynı şarkının başka yüklemesi ayrı şık olmasın
pub(super) fn same_name(t: &Track) -> String {
    let (_, title) = t.scrobble_names();
    let cut = title.split(['(', '[']).next().unwrap_or_default().trim();
    let s = if cut.is_empty() { &title } else { cut };
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// Sorulabilecekler: çalınabilir, tam, ne çok kısa ne uzun; adı aynı olanlardan biri
pub(super) fn askable(list: impl IntoIterator<Item = Track>) -> Vec<Track> {
    let mut names = std::collections::HashSet::new();
    list.into_iter()
        .filter(|t| t.is_playable() && !t.is_preview() && LENGTH.contains(&t.duration_ms()))
        .filter(|t| {
            let n = same_name(t);
            !n.is_empty() && names.insert(n)
        })
        .collect()
}

pub(super) fn shuffled(mut v: Vec<Track>, rng: &mut u64) -> Vec<Track> {
    for i in (1..v.len()).rev() {
        v.swap(i, (next_rand(rng) % (i as u64 + 1)) as usize);
    }
    v
}

impl Round {
    /// Doğru cevap ve havuzdan üç yanlış, karışık sırada
    fn new(track: Track, pool: &[Track], rng: &mut u64) -> Self {
        let others: Vec<Track> = pool.iter().filter(|t| t.id != track.id).cloned().collect();
        let mut options: Vec<Track> = shuffled(others, rng).into_iter().take(3).collect();
        options.push(track.clone());
        Self {
            track,
            options: shuffled(options, rng),
            clip: None,
            asked: false,
            failed: false,
            step: 0,
            wrong: Vec::new(),
            done: None,
            heard: false,
        }
    }
}

impl Game {
    fn new(pool: Vec<Track>, rng: &mut u64) -> Self {
        let mut order = shuffled(pool.clone(), rng);
        let spare = order.split_off(order.len().min(ROUNDS));
        let rounds = order.into_iter().map(|t| Round::new(t, &pool, rng)).collect();
        Self {
            rounds,
            spare,
            pool,
            ..Self::default()
        }
    }

    fn round(&self) -> Option<&Round> {
        self.rounds.get(self.at)
    }

    /// `k`. şık seçildi → bilindi mi; geçersizse None
    fn pick(&mut self, k: usize) -> Option<bool> {
        let r = self.rounds.get_mut(self.at)?;
        if r.done.is_some() || !r.heard || r.wrong.contains(&k) {
            return None;
        }
        let right = r.options.get(k)?.id == r.track.id;
        if right {
            r.done = Some(true);
            self.score += POINTS[r.step];
            self.streak += 1;
            self.best_streak = self.best_streak.max(self.streak);
        } else {
            r.wrong.push(k);
            self.longer();
        }
        Some(right)
    }

    /// Biraz daha uzun dinle; hakkı kalmadıysa soru kaybedilir
    fn longer(&mut self) {
        let Some(r) = self.rounds.get_mut(self.at) else {
            return;
        };
        if r.done.is_some() {
            return;
        }
        if r.step + 1 < STEPS.len() && r.wrong.len() < 3 {
            r.step += 1;
        } else {
            r.done = Some(false);
            self.streak = 0;
        }
    }

    /// Sesi alınamayan sorunun yerine yedekten birini koy
    fn replace(&mut self, i: usize, rng: &mut u64) -> bool {
        let (Some(t), Some(r)) = (self.spare.pop(), self.rounds.get_mut(i)) else {
            return false;
        };
        *r = Round::new(t, &self.pool, rng);
        true
    }

    fn right(&self) -> usize {
        self.rounds.iter().filter(|r| r.done == Some(true)).count()
    }
}

impl App {
    pub(super) fn open_quiz(&mut self) {
        self.navigate(Page::simple(View::Quiz));
    }

    fn quiz_pool(&self, from: Source) -> Vec<Track> {
        match from {
            Source::Likes => askable(self.likes_head(usize::MAX)),
            Source::History => askable(self.history.iter().cloned()),
            Source::Files => askable(self.files.shelf.items.iter().map(|i| i.track.clone())),
            Source::List(id) => {
                let list = self.locals.iter().find(|l| l.id == id);
                askable(list.map(|l| l.tracks.clone()).unwrap_or_default())
            }
        }
    }

    fn quiz_start(&mut self) {
        let pool = self.quiz_pool(self.quiz.source);
        if pool.len() < 4 {
            return;
        }
        let q = &mut self.quiz;
        q.game = Game::new(pool, &mut self.rng);
        q.stage = Stage::Asking;
        q.record = false;
        q.seq += 1;
        q.resume |= self.pstat.active && !self.pstat.paused;
        self.player.pause();
        self.quiz_fetch(0);
        self.quiz_fetch(1);
    }

    /// `i`. sorunun sesini arka planda hazırla
    fn quiz_fetch(&mut self, i: usize) {
        let (seq, at) = (self.quiz.seq, self.quiz.intro.then_some(0.0));
        let Some(r) = self.quiz.game.rounds.get_mut(i).filter(|r| !r.asked) else {
            return;
        };
        r.asked = true;
        let (sc, t, normalize) = (self.sc.clone(), r.track.clone(), self.settings.normalize);
        self.spawn(move || Msg::Quiz {
            seq,
            round: i,
            id: t.id,
            res: highlight::fetch(&sc, &t, at, highlight::LEN, normalize, &AtomicBool::new(false))
                .map(Box::new),
        });
    }

    pub(super) fn quiz_ready(&mut self, seq: u64, i: usize, id: u64, res: Res<Box<Highlight>>) {
        let mine = |r: &&mut Round| r.track.id == id;
        if seq != self.quiz.seq || self.quiz.game.rounds.get_mut(i).filter(mine).is_none() {
            return;
        }
        match res {
            Ok(h) => {
                self.quiz.game.rounds[i].clip = Some(*h);
                if i == self.quiz.game.at && self.quiz.here && self.quiz.stage == Stage::Asking {
                    self.quiz_play();
                }
            }
            Err(_) => {
                if self.quiz.game.replace(i, &mut self.rng) {
                    self.quiz_fetch(i);
                } else {
                    self.quiz.game.rounds[i].failed = true;
                }
            }
        }
    }

    /// Sorunun izin verilen kadarını çal; cevap belliyse tamamını
    fn quiz_play(&mut self) {
        let Some(r) = self.quiz.game.rounds.get_mut(self.quiz.game.at) else {
            return;
        };
        let Some(h) = &r.clip else { return };
        r.heard = true;
        let len = match r.done {
            Some(_) => highlight::LEN,
            None => STEPS[r.step],
        };
        self.player.peek(h.clip.clone(), h.at, len, h.gain.unwrap_or(1.0));
    }

    fn quiz_pick(&mut self, k: usize) {
        if self.quiz.game.pick(k).is_some() {
            self.quiz_play();
        }
    }

    fn quiz_longer(&mut self) {
        if self
            .quiz
            .game
            .round()
            .is_some_and(|r| r.heard && r.done.is_none())
        {
            self.quiz.game.longer();
            self.quiz_play();
        }
    }

    fn quiz_next(&mut self) {
        let g = &mut self.quiz.game;
        g.at += 1;
        let at = g.at;
        if at < g.rounds.len() {
            self.quiz_fetch(at);
            self.quiz_fetch(at + 1);
            self.player.peek_stop();
            self.quiz_play();
            return;
        }
        self.player.peek_stop();
        self.quiz.stage = Stage::Over;
        let (score, streak) = (self.quiz.game.score, self.quiz.game.best_streak);
        let s = &mut self.settings;
        self.quiz.record = score > s.quiz_best;
        s.quiz_best = s.quiz_best.max(score);
        s.quiz_streak = s.quiz_streak.max(streak);
        self.save_settings();
    }

    /// Her karede: sayfadan çıkınca bilmece susar, müzik kaldığı yerden sürer
    pub(super) fn tick_quiz(&mut self) {
        let here = self.page.view == View::Quiz && !self.now.open && !self.mini && self.karaoke.is_none();
        if self.quiz.here && !here {
            self.player.peek_stop();
            if std::mem::take(&mut self.quiz.resume) && self.pstat.active && self.pstat.paused {
                self.player.play();
            }
        }
        self.quiz.here = here;
    }

    /// 1-4 şık, Boşluk yeniden dinle, Enter sıradaki. Tuş bilmeceninse true
    pub(super) fn quiz_keys(&mut self, ctx: &egui::Context) -> bool {
        if !self.quiz.here || self.quiz.stage != Stage::Asking {
            return false;
        }
        let act = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let done = self.quiz.game.round().is_some_and(|r| r.done.is_some());
        for (k, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4]
            .into_iter()
            .enumerate()
        {
            if act(key) {
                self.quiz_pick(k);
                return true;
            }
        }
        if act(Key::Enter) {
            match done {
                true => self.quiz_next(),
                false => self.quiz_longer(),
            }
            return true;
        }
        if act(Key::Space) {
            match done {
                true => self.quiz_next(),
                false => self.quiz_play(),
            }
            return true;
        }
        false
    }

    // ---------- görünüm

    pub(super) fn quiz_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let sa = self.page_scroll("quiz");
        let out = sa.show(ui, |ui| {
            let full = ui.available_width();
            let w = full.min(680.0);
            ui.horizontal_top(|ui| {
                ui.add_space((full - w) / 2.0);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add_space(24.0);
                    self.quiz_title(ui);
                    match self.quiz.stage {
                        Stage::Setup => self.quiz_setup(ui),
                        Stage::Asking => self.quiz_ask(ui, acts),
                        Stage::Over => self.quiz_over(ui, acts),
                    }
                    ui.add_space(30.0);
                });
            });
        });
        self.page.scroll = out.state.offset.y;
    }

    fn quiz_title(&self, ui: &mut egui::Ui) {
        let p = theme::p();
        ui.horizontal(|ui| {
            let title = t!("Şarkı bilmece", "Name that song");
            ui.label(RichText::new(title).font(theme::bold(26.0)).color(p.text));
            let s = &self.settings;
            if s.quiz_best > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let text = tf!(
                        "Rekor {}  ·  en uzun seri {}",
                        "Best {}  ·  longest streak {}",
                        s.quiz_best,
                        s.quiz_streak
                    );
                    ui.label(RichText::new(text).size(13.0).color(p.secondary));
                });
            }
        });
    }

    fn quiz_setup(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        ui.add_space(6.0);
        ui.label(
            RichText::new(t!(
                "Şarkının 1 saniyesi çalar, dört şıktan bilirsin. Bilemezsen biraz daha uzar ama puanı düşer.",
                "You hear one second of a song and pick it from four. Not sure? It gets longer, for fewer points."
            ))
            .size(14.0)
            .color(p.secondary),
        );
        ui.add_space(22.0);
        ui.label(
            RichText::new(t!("Şarkılar nereden gelsin?", "Which songs?"))
                .font(theme::bold(15.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        let mut from: Vec<(Source, String)> = vec![
            (Source::Likes, t!("Beğendiklerim", "My likes").to_owned()),
            (
                Source::History,
                t!("Son dinlediklerim", "Recently played").to_owned(),
            ),
        ];
        if !self.files.shelf.items.is_empty() {
            from.push((Source::Files, t!("Dosyalarım", "My files").to_owned()));
        }
        from.extend(self.locals.iter().map(|l| (Source::List(l.id), l.name.clone())));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (src, name) in &from {
                if widgets::chip(ui, name, self.quiz.source == *src).clicked() {
                    self.quiz.source = *src;
                }
            }
        });
        ui.add_space(20.0);
        ui.label(
            RichText::new(t!("Neresi çalsın?", "Which part?"))
                .font(theme::bold(15.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (intro, name) in [
                (false, t!("En vurucu yeri", "The best part")),
                (true, t!("Başı", "The beginning")),
            ] {
                if widgets::chip(ui, name, self.quiz.intro == intro).clicked() {
                    self.quiz.intro = intro;
                }
            }
        });
        ui.add_space(26.0);
        let n = self.quiz_pool(self.quiz.source).len();
        if n < 4 {
            ui.label(
                RichText::new(tf!(
                    "Bilmece için en az 4 farklı şarkı gerekiyor, burada {} var.",
                    "The quiz needs at least 4 different songs; there are {} here.",
                    n
                ))
                .size(14.0)
                .color(p.secondary),
            );
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            if self.jam.active() {
                let text = t!(
                    "Birlikte dinlerken bilmece oynanmaz: müzik odadakilere de dururdu.",
                    "The quiz is off while listening together: it would pause everyone's music."
                );
                ui.label(RichText::new(text).size(14.0).color(p.secondary));
                return;
            }
            let go = ui.scope(|ui| {
                ui.spacing_mut().button_padding.x = 24.0;
                widgets::accent_button(ui, t!("Başla", "Start")).clicked()
            });
            if go.inner {
                self.quiz_start();
            }
            let text = tf!("{} şarkıdan {} soru", "{} songs, {} questions", n, n.min(ROUNDS));
            ui.label(RichText::new(text).size(13.0).color(p.secondary));
        });
    }

    fn quiz_ask(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let g = &self.quiz.game;
        let (at, n, score, streak) = (g.at, g.rounds.len(), g.score, g.streak);
        let Some(r) = g.round() else { return };
        let (track, step, done) = (r.track.clone(), r.step, r.done);
        let (ready, heard, failed) = (r.clip.is_some(), r.heard, r.failed);
        let options: Vec<(Track, bool)> = r
            .options
            .iter()
            .enumerate()
            .map(|(k, t)| (t.clone(), r.wrong.contains(&k)))
            .collect();
        let start = r.clip.as_ref().map_or(0.0, |h| h.at);
        let sounding = self.pstat.peek.map(|(_, pos)| (pos - start).max(0.0));

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let text = tf!("Soru {} / {}", "Question {} of {}", at + 1, n);
            ui.label(RichText::new(text).size(14.0).color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = tf!("{} puan", "{} points", score);
                ui.label(RichText::new(text).font(theme::bold(15.0)).color(p.text));
                if streak > 1 {
                    let text = tf!("{} seri", "{} in a row", streak);
                    ui.label(RichText::new(text).font(theme::bold(13.0)).color(p.accent));
                }
            });
        });
        ui.add_space(16.0);

        // kapak: cevap belli olana dek gizli
        let room = ui.ctx().screen_rect().height() - 560.0;
        let side = room.clamp(120.0, 220.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), side), Sense::hover());
        let tile = Rect::from_center_size(row.center(), vec2(side, side));
        let rad = theme::r(4.0, 18.0);
        if done.is_some() {
            let tex = track.art_url("t300x300").and_then(|u| self.art_tex(&u));
            widgets::art(ui, tile, tex, track.id, 4.0, false);
        } else {
            let deep = theme::mix(p.accent, Color32::BLACK, 0.55);
            widgets::dgradient(ui.painter(), tile, p.accent, deep);
            ui.painter().text(
                tile.center() - vec2(0.0, 4.0),
                Align2::CENTER_CENTER,
                "?",
                theme::bold(side * 0.5),
                p.on_accent.gamma_multiply(0.9),
            );
        }
        // çalarken kenarında dolan çizgi
        let len = if done.is_some() {
            highlight::LEN
        } else {
            STEPS[step]
        };
        let frac = sounding.map(|s| (s / len).clamp(0.0, 1.0) as f32);
        if let Some(f) = frac {
            let line = Rect::from_min_size(
                pos2(tile.left(), tile.bottom() + 6.0),
                vec2(tile.width() * f, 4.0),
            );
            ui.painter().rect_filled(line, 2.0, p.accent);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
        }
        let hit = ui
            .interact(tile, ui.id().with("quiz_tile"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Yeniden dinle (Boşluk)", "Listen again (Space)"));
        if ready && (hit.hovered() || sounding.is_none()) && done.is_none() {
            let c = tile.right_bottom() - vec2(26.0, 26.0);
            ui.painter().circle_filled(c, 19.0, p.text);
            let icon = Rect::from_center_size(c + vec2(1.5, 0.0), vec2(15.0, 15.0));
            icons::paint(ui.painter(), Icon::Play, icon, p.bg);
        }
        ui.painter()
            .rect_stroke(tile, rad, Stroke::new(1.0_f32, p.outline));
        if hit.clicked() {
            self.quiz_play();
        }
        ui.add_space(16.0);

        // hangi uzunluktayız ya da cevap
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        if done.is_some() {
            let g = one_line(ui, track.title(), theme::bold(17.0), p.text, row.width());
            let x = row.center().x - g.size().x / 2.0;
            ui.painter().galley(pos2(x, row.top()), g, p.text);
            let g = one_line(ui, track.artist(), theme::regular(14.0), p.secondary, row.width());
            let x = row.center().x - g.size().x / 2.0;
            ui.painter().galley(pos2(x, row.top() + 23.0), g, p.secondary);
        } else {
            let gap = 6.0;
            let bw = (row.width().min(420.0) - gap * 4.0) / 5.0;
            let x0 = row.center().x - (bw * 5.0 + gap * 4.0) / 2.0;
            for (k, secs) in STEPS.iter().enumerate() {
                let b = Rect::from_min_size(pos2(x0 + k as f32 * (bw + gap), row.top() + 4.0), vec2(bw, 6.0));
                let on = k <= step;
                let c = if on { p.accent } else { p.surface_hi };
                ui.painter().rect_filled(b, 3.0, c);
                ui.painter().text(
                    pos2(b.center().x, b.bottom() + 6.0),
                    Align2::CENTER_TOP,
                    tf!("{} sn", "{} s", secs),
                    theme::regular(12.0),
                    if k == step { p.text } else { p.secondary },
                );
            }
        }
        ui.add_space(12.0);

        if failed {
            ui.vertical_centered(|ui| {
                let text = t!(
                    "Bu şarkının sesi alınamadı.",
                    "This song's audio couldn't be fetched."
                );
                ui.label(RichText::new(text).color(p.secondary));
                ui.add_space(8.0);
                if widgets::accent_button(ui, t!("Sıradaki", "Next")).clicked() {
                    self.quiz_next();
                }
            });
            return;
        }

        // şıklar
        let gap = 10.0;
        let w = ui.available_width();
        let cols = if w > 520.0 { 2 } else { 1 };
        let bw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let bh = 58.0;
        let rows = options.len().div_ceil(cols);
        let area = vec2(w, rows as f32 * (bh + gap) - gap);
        let (r0, _) = ui.allocate_exact_size(area, Sense::hover());
        let mut picked = None;
        for (k, (t, wrong)) in options.iter().enumerate() {
            let min = r0.min + vec2((k % cols) as f32 * (bw + gap), (k / cols) as f32 * (bh + gap));
            let r = Rect::from_min_size(min, vec2(bw, bh));
            let right = done.is_some() && t.id == track.id;
            let live = heard && done.is_none() && !wrong;
            let resp = ui.interact(r, ui.id().with(("quiz_opt", k)), Sense::click());
            let fill = if right {
                theme::mix(p.bg, GREEN, 0.45)
            } else if *wrong {
                theme::mix(p.bg, RED, 0.28)
            } else if live && resp.hovered() {
                p.surface_hi
            } else {
                p.surface
            };
            ui.painter().rect_filled(r, theme::r(4.0, 14.0), fill);
            let dim = done.is_some() && !right || *wrong || !heard;
            let fg = if dim { p.secondary } else { p.text };
            let badge = Rect::from_center_size(pos2(r.left() + 26.0, r.center().y), vec2(24.0, 24.0));
            if right || *wrong {
                let icon = if right { Icon::Check } else { Icon::Close };
                icons::paint(ui.painter(), icon, badge.shrink(5.0), p.text);
            } else {
                ui.painter()
                    .circle_stroke(badge.center(), 11.5, Stroke::new(1.2_f32, p.faint));
                let n = (k + 1).to_string();
                ui.painter()
                    .text(badge.center(), Align2::CENTER_CENTER, n, theme::bold(12.0), fg);
            }
            let tw = r.width() - 62.0;
            let g = one_line(ui, t.title(), theme::bold(14.0), fg, tw);
            ui.painter().galley(pos2(r.left() + 48.0, r.top() + 11.0), g, fg);
            let g = one_line(ui, t.artist(), theme::regular(12.5), p.secondary, tw);
            ui.painter()
                .galley(pos2(r.left() + 48.0, r.top() + 31.0), g, p.secondary);
            if live && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = Some(k);
            }
        }
        if let Some(k) = picked {
            self.quiz_pick(k);
        }
        ui.add_space(16.0);

        // alt satır
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let middle =
                    |ui: &mut egui::Ui, w: f32| ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                if done.is_some() {
                    middle(ui, 330.0);
                    let last = at + 1 == n;
                    let label = if last {
                        t!("Sonucu gör (Enter)", "See the result (Enter)")
                    } else {
                        t!("Sıradaki (Enter)", "Next (Enter)")
                    };
                    if widgets::accent_button(ui, label).clicked() {
                        self.quiz_next();
                    }
                    let liked = self.is_liked(track.id);
                    let heart = if liked {
                        t!("Beğenildi", "Liked")
                    } else {
                        t!("Beğen", "Like")
                    };
                    if widgets::pill(ui, heart, liked).clicked() {
                        acts.push(Act::Like(track.clone()));
                    }
                    if widgets::pill(ui, t!("Sıraya ekle", "Add to queue"), false).clicked() {
                        acts.push(Act::AddQueue(track.clone()));
                    }
                } else if !ready {
                    middle(ui, 130.0);
                    ui.spinner();
                    let text = t!("Hazırlanıyor…", "Getting ready…");
                    ui.label(RichText::new(text).color(p.secondary));
                } else {
                    middle(ui, 250.0);
                    let next = STEPS.get(step + 1);
                    let label = match next {
                        Some(s) => tf!("Daha uzun dinle: {} sn", "Hear more: {} s", s),
                        None => t!("Bilemedim", "I give up").to_owned(),
                    };
                    if widgets::pill(ui, &label, false)
                        .on_hover_text(t!("Enter", "Enter"))
                        .clicked()
                    {
                        self.quiz_longer();
                    }
                    let text = tf!("bilirsen {} puan", "{} points if right", POINTS[step]);
                    ui.label(RichText::new(text).size(13.0).color(p.secondary));
                }
            });
        });
    }

    fn quiz_over(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let g = &self.quiz.game;
        let (score, right, n, streak) = (g.score, g.right(), g.rounds.len(), g.best_streak);
        let list: Vec<(Track, bool)> = g
            .rounds
            .iter()
            .map(|r| (r.track.clone(), r.done == Some(true)))
            .collect();
        ui.add_space(18.0);
        ui.vertical_centered(|ui| {
            if self.quiz.record {
                let text = t!("Yeni rekor!", "New record!");
                ui.label(RichText::new(text).font(theme::bold(16.0)).color(p.accent));
            }
            ui.label(
                RichText::new(tf!("{} puan", "{} points", score))
                    .font(theme::bold(44.0))
                    .color(p.text),
            );
            let text = tf!(
                "{} / {} doğru  ·  en uzun seri {}",
                "{} / {} right  ·  longest streak {}",
                right,
                n,
                streak
            );
            ui.label(RichText::new(text).size(15.0).color(p.secondary));
        });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.add_space(((ui.available_width() - 330.0) / 2.0).max(0.0));
            if widgets::accent_button(ui, t!("Yeniden oyna", "Play again")).clicked() {
                self.quiz_start();
            }
            if widgets::pill(ui, t!("Ayarları değiştir", "Change settings"), false).clicked() {
                self.quiz.stage = Stage::Setup;
            }
        });
        ui.add_space(22.0);
        let tracks: Vec<Track> = list.iter().map(|(t, _)| t.clone()).collect();
        for (i, (t, ok)) in list.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
            if ui.rect_contains_pointer(r) {
                ui.painter().rect_filled(r, theme::r(3.0, 10.0), p.surface);
            }
            let art = Rect::from_min_size(r.min + vec2(8.0, 6.0), vec2(38.0, 38.0));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, art, tex, t.id, 0.0, false);
            let w = r.width() - 110.0;
            let g = one_line(ui, t.title(), theme::bold(14.0), p.text, w);
            ui.painter()
                .galley(pos2(art.right() + 12.0, r.top() + 7.0), g, p.text);
            let g = one_line(ui, t.artist(), theme::regular(12.5), p.secondary, w);
            ui.painter()
                .galley(pos2(art.right() + 12.0, r.top() + 27.0), g, p.secondary);
            let mark = Rect::from_center_size(pos2(r.right() - 24.0, r.center().y), vec2(14.0, 14.0));
            let (icon, c) = if *ok {
                (Icon::Check, GREEN)
            } else {
                (Icon::Close, RED)
            };
            icons::paint(ui.painter(), icon, mark, c);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::PlayList(tracks.clone(), i));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u64, title: &str, ms: u64) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "duration": ms,
            "media": {"transcodings": [{
                "url": "https://x/s", "preset": "aac_160k",
                "format": {"protocol": "hls", "mime_type": "audio/mp4; codecs=\"mp4a.40.2\""}
            }]}
        }))
        .unwrap()
    }

    fn pool(n: u64) -> Vec<Track> {
        (0..n)
            .map(|i| track(i + 1, &format!("Şarkı {i}"), 180_000))
            .collect()
    }

    #[test]
    fn only_songs_that_can_be_told_apart() {
        let v = askable([
            track(1, "Neon Rain", 180_000),
            track(2, "neon rain (slowed)", 200_000),
            track(3, "Kısa ses", 9_000),
            track(4, "Uzun set", 3 * 3_600_000),
            track(5, "Glass", 180_000),
            track(6, "***", 180_000),
        ]);
        assert_eq!(v.iter().map(|t| t.id).collect::<Vec<_>>(), [1, 5]);
    }

    #[test]
    fn rounds_have_four_options_with_the_answer() {
        let mut rng = 7;
        let g = Game::new(pool(25), &mut rng);
        assert_eq!((g.rounds.len(), g.spare.len()), (ROUNDS, 15));
        for r in &g.rounds {
            let ids: std::collections::HashSet<u64> = r.options.iter().map(|t| t.id).collect();
            assert!(ids.len() == 4 && ids.contains(&r.track.id));
        }
        // cevap hep aynı yerde durmaz
        let at = |r: &Round| r.options.iter().position(|t| t.id == r.track.id);
        assert!(g.rounds.iter().any(|r| at(r) != at(&g.rounds[0])));
        assert_eq!(Game::new(pool(4), &mut rng).rounds.len(), 4);
    }

    #[test]
    fn points_drop_with_every_mistake() {
        let mut rng = 3;
        let mut g = Game::new(pool(12), &mut rng);
        let answer = |g: &Game| {
            let r = g.round().unwrap();
            r.options.iter().position(|t| t.id == r.track.id).unwrap()
        };
        let a = answer(&g);
        assert_eq!(g.pick(a), None); // dinlemeden seçilmez
        g.rounds[0].heard = true;
        assert_eq!(g.pick(a), Some(true));
        assert_eq!((g.score, g.streak), (100, 1));
        assert_eq!(g.pick(a), None);
        // bir yanlış, bir "daha uzun": üçüncü uzunlukta bilinir
        g.at = 1;
        g.rounds[1].heard = true;
        let a = answer(&g);
        assert_eq!(g.pick((a + 1) % 4), Some(false));
        assert_eq!(g.pick((a + 1) % 4), None); // elenen şık
        g.longer();
        assert_eq!(g.pick(a), Some(true));
        assert_eq!((g.score, g.streak, g.best_streak), (160, 2, 2));
        // üç yanlış: soru gider, seri sıfırlanır
        g.at = 2;
        g.rounds[2].heard = true;
        let a = answer(&g);
        for k in 1..4 {
            g.pick((a + k) % 4);
        }
        assert_eq!((g.rounds[2].done, g.streak, g.best_streak), (Some(false), 0, 2));
        // hiç denemeden uzata uzata da biter
        g.at = 3;
        for _ in 0..STEPS.len() {
            g.longer();
        }
        assert_eq!(g.rounds[3].done, Some(false));
        assert_eq!(g.right(), 2);
        assert!(g.replace(5, &mut rng) && g.replace(5, &mut rng) && !g.replace(5, &mut rng));
    }
}
