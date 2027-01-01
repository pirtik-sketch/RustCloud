//! Rust, app/quiz.rs, şarkı bilmece — iki oyun: beğendiğin (ya da listendeki) şarkılardan birinin 1 saniyesi çalar,
//! bilemezsen biraz daha uzar; ya da şarkı bir satırdan önce susar, devamını bulursun (blank.rs). Dört şık, 10'dan
//! sonsuza kadar soru, seri ve rekor; cevaplanan sorulara dönülebilir. Yalnızca sorulan bölümün sesi indirilir
//! (highlight.rs). Telefonlarla yarış: race.rs

use super::pages::Act;
use super::widgets::{self, one_line};
use super::{App, Msg, Page, View};
use crate::blank;
use crate::highlight::{self, Highlight};
use crate::icons::{self, Icon};
use crate::lyrics;
use crate::sc::{Res, Track};
use crate::theme;
use crate::util::next_rand;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Modifiers, Rect, RichText, Sense, Stroke};
use std::sync::atomic::AtomicBool;

/// Her denemede kaç saniye çalar ve bilince kaç puan
pub(super) const STEPS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, highlight::LEN];
const POINTS: [u32; 5] = [100, 80, 60, 40, 20];
/// Sözü tamamlada kaçıncı denemede kaç puan
const LINE_POINTS: [u32; 3] = [100, 50, 20];
/// Cevap belli olunca söylenen satır bu kadar çalar, sn
const SUNG: f64 = 6.0;
/// Seçilebilen soru sayıları; 0 = sonsuz
pub(super) const COUNTS: [u32; 5] = [10, 20, 30, 50, 0];
/// Rekoru hep tutulan en kısa oyun
const SHORT: usize = 10;
/// Bu kadar uzaktaki soruların sesi bellekten atılır; dönülünce yeniden iner
const KEPT: usize = 4;
/// Şeritte en çok bu kadar soru görünür
const STRIP: usize = 50;
/// Zamanlı sözü olan şarkı ararken bir seferde bakılan şarkı sayısı
const TRIES: usize = 5;
/// Sorulacak şarkının süresi, ms: kısa sesler ve uzun setler sorulmaz
const LENGTH: std::ops::Range<u64> = 45_000..15 * 60_000;
pub(super) const GREEN: Color32 = Color32::from_rgb(48, 178, 92);
const RED: Color32 = Color32::from_rgb(214, 64, 58);

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) enum Kind {
    /// kısa bir anından şarkıyı bil
    #[default]
    Name,
    /// sözü tamamla
    Line,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Source {
    #[default]
    Likes,
    History,
    Files,
    List(u64),
}

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Stage {
    #[default]
    Setup,
    Asking,
    Over,
    /// telefonlarla yarış (race.rs)
    Race,
}

#[derive(Default)]
pub(super) struct Quiz {
    pub stage: Stage,
    pub kind: Kind,
    pub source: Source,
    /// en bilinen yeri yerine başı çalsın
    intro: bool,
    pub game: Game,
    /// her oyunda artar: eski oyundan geç gelen sesler atılır
    pub seq: u64,
    /// sayfa açık mıydı ve bilmece başlarken müzik çalıyor muydu
    pub here: bool,
    pub resume: bool,
    /// bu oyunda rekor kırıldı
    record: bool,
    /// zamanlı sözü olan şarkı çıkmadı
    pub wordless: bool,
    /// oyun yarıda bırakılıp ayarlara dönüldü: sürdürülebilir
    pub paused: bool,
}

pub(super) struct Choice {
    pub title: String,
    /// sanatçı; sözde boş
    pub sub: String,
}

/// Sözü tamamla sorusu
pub(super) struct Cut {
    /// susulan an, bölümün başından sn
    pub at: f64,
    /// susmadan önceki satırlar ve söylendikleri saniye
    pub before: Vec<(f64, String)>,
}

pub(super) struct Round {
    pub track: Track,
    pub choices: Vec<Choice>,
    pub right: usize,
    pub cut: Option<Cut>,
    pub clip: Option<Highlight>,
    asked: bool,
    pub failed: bool,
    /// kaçıncı uzunluk (STEPS)
    step: usize,
    /// elenen şıklar
    wrong: Vec<usize>,
    /// sonuç: Some(bildi mi)
    pub done: Option<bool>,
    /// en az bir kez dinlendi
    heard: bool,
    /// bu sorudan kazanılan
    points: u32,
    /// sesin parçadaki yeri ve uzunluğu, sn: atılınca aynısı yeniden iner
    span: Option<(f64, f64)>,
}

#[derive(Default)]
pub(super) struct Game {
    kind: Kind,
    /// seçilen soru sayısı; 0 = sonsuz
    count: u32,
    rounds: Vec<Round>,
    /// soru sayısı (sonsuzda `usize::MAX`); sözü tamamlada sorular oynandıkça hazırlanır
    pub total: usize,
    waiting: usize,
    /// sesi alınamayan sorunun yerine geçecekler
    spare: Vec<Track>,
    /// şıklar için bütün şarkılar
    pool: Vec<Track>,
    pub at: usize,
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
    pub fn new(track: Track, pool: &[Track], rng: &mut u64) -> Self {
        let others: Vec<Track> = pool.iter().filter(|t| t.id != track.id).cloned().collect();
        let mut options: Vec<Track> = shuffled(others, rng).into_iter().take(3).collect();
        let right = (next_rand(rng) % (options.len() as u64 + 1)) as usize;
        options.insert(right, track.clone());
        let choice = |t: &Track| Choice {
            title: t.title().to_owned(),
            sub: t.artist().to_owned(),
        };
        Self {
            choices: options.iter().map(choice).collect(),
            ..Self::bare(track, right)
        }
    }

    fn bare(track: Track, right: usize) -> Self {
        Self {
            track,
            choices: Vec::new(),
            right,
            cut: None,
            clip: None,
            asked: false,
            failed: false,
            step: 0,
            wrong: Vec::new(),
            done: None,
            heard: false,
            points: 0,
            span: None,
        }
    }
}

/// Sıradaki şarkılardan zamanlı sözü ve sorulacak satırı olan ilkini bul, sesini getir.
/// Dönen liste bakılmayanlar: bir sonraki soruda kullanılır
pub(super) fn line_round(
    sc: &crate::sc::Sc,
    mut from: Vec<Track>,
    normalize: bool,
    now: i64,
    mut rng: u64,
) -> (Option<Box<Round>>, Vec<Track>) {
    while !from.is_empty() {
        let t = from.remove(0);
        let Ok(st) = lyrics::load(sc, &t, now) else {
            continue;
        };
        let Some(l) = st.lyrics.as_ref().filter(|l| l.synced && !l.instrumental) else {
            continue;
        };
        let Some(b) = blank::pick(&l.lines, &mut rng) else {
            continue;
        };
        let secs = |ms: u64| st.track_ms(ms) as f64 / 1000.0;
        let start = (secs(l.lines[b.from].ms) - 0.3).max(0.0);
        let at = secs(l.lines[b.line].ms) - 0.15 - start;
        if secs(l.lines[b.line].ms) + 2.0 > t.duration_ms() as f64 / 1000.0 || at < 3.0 {
            continue;
        }
        let never = AtomicBool::new(false);
        let Ok(h) = highlight::fetch(sc, &t, Some(start), at + SUNG, normalize, &never) else {
            continue;
        };
        let before = l.lines[b.from..b.line]
            .iter()
            .filter(|x| !x.text.trim().is_empty())
            .map(|x| (secs(x.ms) - start, x.text.trim().to_owned()))
            .collect();
        let choice = |text: String| Choice {
            title: text,
            sub: String::new(),
        };
        let round = Round {
            choices: b.choices.into_iter().map(choice).collect(),
            cut: Some(Cut { at, before }),
            span: Some((start, at + SUNG)),
            clip: Some(h),
            asked: true,
            ..Round::bare(t, b.right)
        };
        return (Some(Box::new(round)), from);
    }
    (None, from)
}

impl Game {
    fn new(kind: Kind, pool: Vec<Track>, count: u32, rng: &mut u64) -> Self {
        let mut order = shuffled(pool.clone(), rng);
        let total = match count {
            0 => usize::MAX,
            n => order.len().min(n as usize),
        };
        let (rounds, spare) = match kind {
            Kind::Name => {
                // sonsuzda gerisi oynandıkça eklenir (grow)
                let first = if count == 0 { 3 } else { total };
                let spare = order.split_off(first.min(order.len()));
                let rounds = order.into_iter().map(|t| Round::new(t, &pool, rng)).collect();
                (rounds, spare)
            }
            Kind::Line => (Vec::new(), order),
        };
        Self {
            kind,
            count,
            rounds,
            total,
            spare,
            pool,
            ..Self::default()
        }
    }

    pub fn endless(&self) -> bool {
        self.total == usize::MAX
    }

    /// Cevaplanmamış ilk soru: buraya kadar olanlara dönülebilir
    fn front(&self) -> usize {
        let open = |r: &Round| r.done.is_none() && !r.failed;
        self.rounds.iter().position(open).unwrap_or(self.rounds.len())
    }

    /// Sonsuz oyunda şarkılar bitince hepsi yeniden karılır; son sorulanlar en sona kalır
    fn refill(&mut self, rng: &mut u64) {
        if !self.endless() || !self.spare.is_empty() {
            return;
        }
        let recent: Vec<u64> = self
            .rounds
            .iter()
            .rev()
            .take(self.pool.len() / 2)
            .map(|r| r.track.id)
            .collect();
        let all = shuffled(self.pool.clone(), rng);
        // yedekten sondan alınır
        let (mut late, soon): (Vec<Track>, Vec<Track>) =
            all.into_iter().partition(|t| recent.contains(&t.id));
        late.extend(soon);
        self.spare = late;
    }

    /// Sonsuz oyunda sıradaki sorular hazır dursun
    fn grow(&mut self, rng: &mut u64) {
        while self.endless() && self.kind == Kind::Name && self.rounds.len() < self.at + 3 {
            self.refill(rng);
            let Some(t) = self.spare.pop() else { return };
            let r = Round::new(t, &self.pool, rng);
            self.rounds.push(r);
        }
    }

    /// Uzakta kalan soruların sesini bırak
    fn slim(&mut self) {
        let at = self.at;
        for (i, r) in self.rounds.iter_mut().enumerate() {
            if i.abs_diff(at) > KEPT && r.clip.take().is_some() {
                r.asked = false;
            }
        }
    }

    /// İlk `n` soruda toplanan puan
    fn score_of(&self, n: usize) -> u32 {
        self.rounds.iter().take(n).map(|r| r.points).sum()
    }

    pub fn round(&self) -> Option<&Round> {
        self.rounds.get(self.at)
    }

    pub fn round_mut(&mut self) -> Option<&mut Round> {
        self.rounds.get_mut(self.at)
    }

    pub fn tracks(&self) -> Vec<Track> {
        self.rounds.iter().map(|r| r.track.clone()).collect()
    }

    /// `k`. şık seçildi → bilindi mi; geçersizse None
    fn pick(&mut self, k: usize) -> Option<bool> {
        let r = self.rounds.get_mut(self.at)?;
        if r.done.is_some() || !r.heard || r.wrong.contains(&k) {
            return None;
        }
        if k >= r.choices.len() {
            return None;
        }
        let right = k == r.right;
        if right {
            r.done = Some(true);
            r.points = match self.kind {
                Kind::Name => POINTS[r.step],
                Kind::Line => LINE_POINTS[r.wrong.len().min(2)],
            };
            self.score += r.points;
            self.streak += 1;
            self.best_streak = self.best_streak.max(self.streak);
        } else {
            r.wrong.push(k);
            match self.kind {
                Kind::Name => self.longer(),
                Kind::Line if r.wrong.len() > 2 => self.give_up(),
                Kind::Line => {}
            }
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
        if r.step + 1 < STEPS.len() && r.wrong.len() < 3 && self.kind == Kind::Name {
            r.step += 1;
        } else {
            self.give_up();
        }
    }

    fn give_up(&mut self) {
        if let Some(r) = self.rounds.get_mut(self.at) {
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

    pub(super) fn open_line_game(&mut self) {
        self.open_quiz();
        if self.quiz.stage != Stage::Asking {
            self.quiz.stage = Stage::Setup;
            self.quiz.kind = Kind::Line;
        }
    }

    pub(super) fn quiz_pool(&self, from: Source) -> Vec<Track> {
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
        self.quiz.stage = Stage::Asking;
        self.quiz_new_game(pool);
        self.quiz_ahead();
    }

    /// Oyunu bozmadan ayarlara dön
    fn quiz_pause(&mut self) {
        self.player.peek_stop();
        self.quiz.stage = Stage::Setup;
        self.quiz.paused = true;
        self.quiz_music_back();
    }

    fn quiz_continue(&mut self) {
        self.quiz.stage = Stage::Asking;
        self.quiz.paused = false;
        self.quiz.kind = self.quiz.game.kind;
        self.quiz.resume |= self.pstat.active && !self.pstat.paused;
        self.player.pause();
        self.quiz_ahead();
        self.quiz_play();
    }

    /// Kalan soruları sormadan sonuca geç
    fn quiz_stop(&mut self) {
        self.player.peek_stop();
        self.quiz.seq += 1; // yoldaki sesler atılır
        self.quiz.paused = false;
        let g = &mut self.quiz.game;
        g.rounds.retain(|r| r.done.is_some());
        g.total = g.rounds.len();
        match g.total {
            0 => self.quiz.stage = Stage::Setup,
            _ => self.quiz_finish(),
        }
    }

    /// Cevaplanmış bir soruya dön ya da kalınan soruya git
    fn quiz_go(&mut self, i: usize) {
        let g = &mut self.quiz.game;
        if i == g.at || i > g.front() || i >= g.total {
            return;
        }
        g.at = i;
        self.player.peek_stop();
        self.quiz_ahead();
        self.quiz_play();
    }

    /// Geri: oyun → ayarlar, sonuç → ayarlar, yarış → sonuç → karekod → ayarlar. Yapacak bir şey yoksa false
    pub(super) fn quiz_back(&mut self) -> bool {
        match self.quiz.stage {
            Stage::Setup => return false,
            Stage::Asking => self.quiz_pause(),
            Stage::Over => self.quiz.stage = Stage::Setup,
            Stage::Race => self.race_back(),
        }
        true
    }

    /// Seçilen uzunluktaki oyunun rekoru
    pub(super) fn quiz_record(&self, kind: Kind) -> u32 {
        let s = &self.settings;
        let (short, long) = match kind {
            Kind::Name => (s.quiz_best, &s.quiz_long),
            Kind::Line => (s.line_best, &s.line_long),
        };
        match s.quiz_rounds as usize {
            SHORT => short,
            _ => long.get(&s.quiz_rounds).copied().unwrap_or(0),
        }
    }

    pub(super) fn quiz_new_game(&mut self, pool: Vec<Track>) {
        let q = &mut self.quiz;
        q.game = Game::new(q.kind, pool, self.settings.quiz_rounds, &mut self.rng);
        (q.record, q.wordless, q.paused) = (false, false, false);
        q.seq += 1;
        q.resume |= self.pstat.active && !self.pstat.paused;
        self.player.pause();
    }

    /// Sıradaki iki soruyu hazırla
    pub(super) fn quiz_ahead(&mut self) {
        let at = self.quiz.game.at;
        self.quiz.game.slim();
        self.quiz.game.grow(&mut self.rng);
        if self.quiz.game.kind == Kind::Name || self.quiz.game.round().is_some_and(|r| r.clip.is_none()) {
            self.quiz_fetch(at);
        }
        if self.quiz.game.kind == Kind::Name {
            self.quiz_fetch(at + 1);
            return;
        }
        loop {
            let g = &mut self.quiz.game;
            let have = g.rounds.len() + g.waiting;
            if have >= g.total.min(at + 3) {
                return;
            }
            // hiç sözlü şarkı çıkmadıysa baştan karmanın yararı yok
            if g.waiting == 0 && !g.rounds.is_empty() {
                g.refill(&mut self.rng);
            }
            if g.spare.is_empty() {
                return;
            }
            let from = g.spare.split_off(g.spare.len().saturating_sub(TRIES));
            g.waiting += 1;
            let (sc, normalize, seq) = (self.sc.clone(), self.settings.normalize, self.quiz.seq);
            let (now, rng) = (super::pages::now_unix(), next_rand(&mut self.rng) | 1);
            self.spawn(move || {
                let (round, rest) = line_round(&sc, from, normalize, now, rng);
                Msg::QuizLine { seq, round, rest }
            });
        }
    }

    pub(super) fn quiz_line_ready(&mut self, seq: u64, round: Option<Box<Round>>, rest: Vec<Track>) {
        let (racing, asking) = (self.quiz.stage == Stage::Race, self.quiz.stage == Stage::Asking);
        if seq != self.quiz.seq || !racing && !asking && !self.quiz.paused {
            return;
        }
        let g = &mut self.quiz.game;
        g.waiting -= 1;
        g.spare.extend(rest);
        let came = round.is_some();
        g.rounds.extend(round.map(|r| *r));
        // yoldaki isteklerin elinde geri gelecek şarkılar var: hepsi dönmeden oyun kısaltılmaz
        if g.spare.is_empty() && g.waiting == 0 && (!g.endless() || g.rounds.is_empty()) {
            g.total = g.total.min(g.rounds.len());
        }
        let (at, n, total) = (g.at, g.rounds.len(), g.total);
        if racing {
            self.quiz_ahead(); // gerisi tick_race'te
            return;
        }
        if total == 0 {
            self.quiz.stage = Stage::Setup;
            (self.quiz.wordless, self.quiz.paused) = (true, false);
            return;
        }
        if !asking {
            return;
        }
        self.quiz_ahead();
        if came && n == at + 1 && self.quiz.here {
            self.quiz_play();
        } else if at >= total {
            self.quiz_finish();
        }
    }

    /// `i`. sorunun sesini arka planda hazırla
    fn quiz_fetch(&mut self, i: usize) {
        let (seq, at) = (self.quiz.seq, self.quiz.intro.then_some(0.0));
        let Some(r) = self.quiz.game.rounds.get_mut(i).filter(|r| !r.asked) else {
            return;
        };
        r.asked = true;
        let (at, len) = r.span.map_or((at, highlight::LEN), |(at, len)| (Some(at), len));
        let (sc, t, normalize) = (self.sc.clone(), r.track.clone(), self.settings.normalize);
        self.spawn(move || Msg::Quiz {
            seq,
            round: i,
            id: t.id,
            res: highlight::fetch(&sc, &t, at, len, normalize, &AtomicBool::new(false)).map(Box::new),
        });
    }

    pub(super) fn quiz_ready(&mut self, seq: u64, i: usize, id: u64, res: Res<Box<Highlight>>) {
        let mine = |r: &&mut Round| r.track.id == id;
        if seq != self.quiz.seq || self.quiz.game.rounds.get_mut(i).filter(mine).is_none() {
            return;
        }
        match res {
            Ok(h) => {
                let r = &mut self.quiz.game.rounds[i];
                r.span = r.span.or(Some((h.song_at, highlight::LEN)));
                r.clip = Some(*h);
                if i == self.quiz.game.at && self.quiz.here && self.quiz.stage == Stage::Asking {
                    self.quiz_play();
                }
            }
            // cevaplanmış soruya dönülmüştü: sesi gelmezse de cevabı durur
            Err(_) if self.quiz.game.rounds[i].done.is_some() => self.quiz.game.rounds[i].asked = false,
            Err(_) => {
                self.quiz.game.refill(&mut self.rng);
                if self.quiz.game.replace(i, &mut self.rng) {
                    self.quiz_fetch(i);
                } else {
                    self.quiz.game.rounds[i].failed = true;
                }
            }
        }
    }

    /// Sorunun izin verilen kadarını çal; cevap belliyse tamamını
    pub(super) fn quiz_play(&mut self) {
        let Some(r) = self.quiz.game.rounds.get_mut(self.quiz.game.at) else {
            return;
        };
        let Some(h) = &r.clip else { return };
        r.heard = true;
        let (from, len) = match (&r.cut, r.done) {
            (None, Some(_)) => (0.0, highlight::LEN),
            (None, None) => (0.0, STEPS[r.step]),
            (Some(c), None) => (0.0, c.at),
            // cevap belli: satırın söylendiği yer
            (Some(c), Some(_)) => ((c.at - 0.3).max(0.0), SUNG),
        };
        let gain = h.gain.unwrap_or(1.0);
        self.player.peek(h.clip.clone(), h.at + from, len, gain);
    }

    fn quiz_pick(&mut self, k: usize) {
        let Some(right) = self.quiz.game.pick(k) else {
            return;
        };
        let over = self.quiz.game.round().is_some_and(|r| r.done.is_some());
        if right || over || self.quiz.game.kind == Kind::Name {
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
        self.player.peek_stop();
        self.quiz.game.at += 1;
        if self.quiz.game.at < self.quiz.game.total {
            self.quiz_ahead();
            self.quiz_play();
        } else {
            self.quiz_finish();
        }
    }

    fn quiz_finish(&mut self) {
        self.quiz.stage = Stage::Over;
        let g = &self.quiz.game;
        let s = &mut self.settings;
        let (short, longest, long) = match g.kind {
            Kind::Name => (&mut s.quiz_best, &mut s.quiz_streak, &mut s.quiz_long),
            Kind::Line => (&mut s.line_best, &mut s.line_streak, &mut s.line_long),
        };
        *longest = (*longest).max(g.best_streak);
        // uzun oyunun ilk on sorusu on soruluk oyunun rekorunu da kırabilir
        let first = g.score_of(SHORT);
        let mut record = first > *short;
        *short = (*short).max(first);
        if g.count as usize != SHORT {
            let best = long.entry(g.count).or_default();
            record = g.score > *best;
            *best = (*best).max(g.score);
        }
        self.quiz.record = record;
        self.save_settings();
        if self.quiz.record {
            self.story_refresh(true); // rozeti olabilir
        }
    }

    /// Her karede: sayfadan çıkınca bilmece susar, müzik kaldığı yerden sürer
    pub(super) fn tick_quiz(&mut self) {
        self.tick_race();
        let here = self.page.view == View::Quiz && !self.now.open && !self.mini && self.karaoke.is_none();
        if self.quiz.here && !here {
            self.player.peek_stop();
            self.quiz_music_back();
        }
        self.quiz.here = here;
    }

    /// Bilmece başlarken çalan müzik sürsün
    fn quiz_music_back(&mut self) {
        if std::mem::take(&mut self.quiz.resume) && self.pstat.active && self.pstat.paused {
            self.player.play();
        }
    }

    /// 1-4 şık, Boşluk yeniden dinle, Enter sıradaki, ←/→ cevaplanan sorular. Tuş bilmeceninse true
    pub(super) fn quiz_keys(&mut self, ctx: &egui::Context) -> bool {
        if self.race_keys(ctx) {
            return true;
        }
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
        let at = self.quiz.game.at;
        if act(Key::ArrowLeft) || act(Key::Backspace) {
            self.quiz_go(at.saturating_sub(1));
            return true;
        }
        if act(Key::ArrowRight) {
            self.quiz_go(at + 1);
            return true;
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
            let w = full.min(if self.race.on { 1000.0 } else { 680.0 });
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
                        Stage::Race => self.race_page(ui, acts),
                    }
                    ui.add_space(30.0);
                });
            });
        });
        self.page.scroll = out.state.offset.y;
    }

    fn quiz_title(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let mut back = false;
        widgets::hrow(ui, 38.0, |ui| {
            let s = &self.settings;
            let (title, streak) = match self.quiz.kind {
                Kind::Name => (t!("Şarkı bilmece", "Name that song"), s.quiz_streak),
                Kind::Line => (t!("Sözü tamamla", "Finish the lyric"), s.line_streak),
            };
            let best = self.quiz_record(self.quiz.kind);
            let hint = match self.quiz.stage {
                Stage::Asking => t!(
                    "Ayarlara dön; oyun kaldığı yerde durur",
                    "Back to setup; the game waits"
                ),
                Stage::Race => t!("Yarıştan çık", "Leave the race"),
                _ => t!("Geri", "Back"),
            };
            back = step_arrow(ui, Icon::Back, 18.0, true, hint);
            ui.add_space(4.0);
            ui.label(RichText::new(title).font(theme::bold(26.0)).color(p.text));
            if best > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let text = tf!(
                        "Rekor {}  ·  en uzun seri {}",
                        "Best {}  ·  longest streak {}",
                        best,
                        streak
                    );
                    ui.label(RichText::new(text).size(13.0).color(p.secondary));
                });
            }
        });
        if back {
            self.nav_back();
        }
    }

    /// Yarım kalan oyun: sürdür ya da sonucuna bak
    fn quiz_waiting(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let g = &self.quiz.game;
        let name = match g.kind {
            Kind::Name => t!("Şarkı bilmece", "Name that song"),
            Kind::Line => t!("Sözü tamamla", "Finish the lyric"),
        };
        let front = g.front();
        let asked = match g.endless() {
            true => tf!("Soru {}", "Question {}", front + 1),
            false => tf!(
                "Soru {} / {}",
                "Question {} of {}",
                (front + 1).min(g.total),
                g.total
            ),
        };
        let text = tf!(
            "{}  ·  {}  ·  {} puan",
            "{}  ·  {}  ·  {} points",
            name,
            asked,
            g.score
        );
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
        ui.painter().rect_filled(r, theme::r(4.0, 16.0), p.card);
        let w = r.width() - 300.0;
        let head = t!("Yarım kalan oyun", "Unfinished game");
        let g = one_line(ui, head, theme::bold(16.0), p.text, w);
        ui.painter().galley(r.min + vec2(18.0, 16.0), g, p.text);
        let g = one_line(ui, &text, theme::regular(13.0), p.secondary, w);
        ui.painter().galley(r.min + vec2(18.0, 40.0), g, p.secondary);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("quiz_waiting")
                .max_rect(r.shrink2(vec2(18.0, 18.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 10.0;
        if widgets::accent_button(&mut child, t!("Devam et", "Continue")).clicked() {
            self.quiz_continue();
        } else if widgets::pill(&mut child, t!("Bitir", "Finish"), false)
            .on_hover_text(t!("Sonucu gör", "See the result"))
            .clicked()
        {
            self.quiz_stop();
        }
        ui.add_space(20.0);
    }

    /// Kaç soru? (bilmecenin ayarında ve yarışın bekleme ekranında)
    pub(super) fn quiz_counts(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for n in COUNTS {
                let name = match n {
                    0 => t!("Sonsuz", "Endless").to_owned(),
                    n => n.to_string(),
                };
                if widgets::chip(ui, &name, self.settings.quiz_rounds == n).clicked() {
                    self.settings.quiz_rounds = n;
                    self.save_settings();
                }
            }
        });
    }

    fn quiz_setup(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        ui.add_space(6.0);
        if self.quiz.paused {
            self.quiz_waiting(ui);
            if self.quiz.stage != Stage::Setup {
                return;
            }
        }
        let name = self.quiz.kind == Kind::Name;
        let text = if name {
            t!(
                "Şarkının 1 saniyesi çalar, dört şıktan bilirsin. Bilemezsen biraz daha uzar ama puanı düşer.",
                "You hear one second of a song and pick it from four. Not sure? It gets longer, for fewer points."
            )
        } else {
            t!(
                "Şarkı çalar, bir satırdan hemen önce susar. Devamında ne söylediğini dört şıktan bilirsin.",
                "The song plays and stops right before a line. Pick what comes next from four."
            )
        };
        ui.label(RichText::new(text).size(14.0).color(p.secondary));
        ui.add_space(22.0);
        ui.label(
            RichText::new(t!("Hangi oyun?", "Which game?"))
                .font(theme::bold(15.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (kind, name) in [
                (Kind::Name, t!("Şarkıyı bil", "Name the song")),
                (Kind::Line, t!("Sözü tamamla", "Finish the lyric")),
            ] {
                if widgets::chip(ui, name, self.quiz.kind == kind).clicked() {
                    self.quiz.kind = kind;
                    self.quiz.wordless = false;
                }
            }
        });
        ui.add_space(20.0);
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
        if name {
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
        }
        ui.add_space(20.0);
        ui.label(
            RichText::new(t!("Kaç soru?", "How many questions?"))
                .font(theme::bold(15.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        self.quiz_counts(ui);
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
            if widgets::pill(ui, t!("Telefonlarla yarış", "Race on phones"), false)
                .on_hover_text(t!(
                    "Arkadaşların telefonlarından cevap verir",
                    "Your friends answer on their phones"
                ))
                .clicked()
            {
                self.race_open();
            }
            let text = match self.settings.quiz_rounds as usize {
                0 => tf!("{} şarkı, sen bitirene dek", "{} songs, until you stop", n),
                k => tf!("{} şarkıdan {} soru", "{} songs, {} questions", n, n.min(k)),
            };
            ui.label(RichText::new(text).size(13.0).color(p.secondary));
        });
        if self.quiz.wordless {
            ui.add_space(14.0);
            let text = t!(
                "Bu şarkılarda zamanlı sözü olan çıkmadı. Başka bir kaynak dene.",
                "None of these songs have timed lyrics. Try another source."
            );
            ui.label(RichText::new(text).size(13.5).color(p.accent));
        }
    }

    fn quiz_ask(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let g = &self.quiz.game;
        let (at, n, score, streak, front) = (g.at, g.total, g.score, g.streak, g.front());
        let text = match g.endless() {
            true => tf!("Soru {}", "Question {}", at + 1),
            false => tf!("Soru {} / {}", "Question {} of {}", at + 1, n),
        };
        let mut go = None;
        let mut stop = false;
        widgets::hrow(ui, 32.0, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let tip = t!("Önceki soru (←)", "Previous question (←)");
            if step_arrow(ui, Icon::Back, 14.0, at > 0, tip) {
                go = Some(at - 1);
            }
            ui.label(RichText::new(text).size(14.0).color(p.secondary));
            let tip = t!("Sonraki soru (→)", "Next question (→)");
            if step_arrow(ui, Icon::Forward, 14.0, at < front && at + 1 < n, tip) {
                go = Some(at + 1);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if front > 0 {
                    stop = widgets::pill(ui, t!("Bitir", "Finish"), false)
                        .on_hover_text(t!("Sonucu gör", "See the result"))
                        .clicked();
                }
                let text = tf!("{} puan", "{} points", score);
                ui.label(RichText::new(text).font(theme::bold(15.0)).color(p.text));
                if streak > 1 {
                    let text = tf!("{} seri", "{} in a row", streak);
                    ui.label(RichText::new(text).font(theme::bold(13.0)).color(p.accent));
                }
            });
        });
        ui.add_space(6.0);
        go = self.quiz_strip(ui).or(go);
        if stop {
            return self.quiz_stop();
        }
        if let Some(i) = go {
            self.quiz_go(i);
        }
        ui.add_space(12.0);
        let Some(r) = self.quiz.game.round() else {
            // sözü tamamla: uygun şarkı aranıyor
            ui.add_space(120.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(26.0));
                ui.add_space(10.0);
                let text = t!(
                    "Sözleri olan bir şarkı aranıyor…",
                    "Looking for a song with lyrics…"
                );
                ui.label(RichText::new(text).color(p.secondary));
            });
            return;
        };
        let (track, step, done) = (r.track.clone(), r.step, r.done);
        let (ready, heard, failed) = (r.clip.is_some(), r.heard, r.failed);
        let (right, tries) = (r.right, r.wrong.len());
        let choices: Vec<(String, String, bool)> = r
            .choices
            .iter()
            .enumerate()
            .map(|(k, c)| (c.title.clone(), c.sub.clone(), r.wrong.contains(&k)))
            .collect();
        let start = r.clip.as_ref().map_or(0.0, |h| h.at);
        let sounding = self.pstat.peek.map(|(_, pos)| (pos - start).max(0.0));
        let line = r.cut.is_some();
        if line {
            self.line_stage(ui, sounding);
        } else {
            self.name_stage(ui, &track, step, done, ready, sounding);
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
        let cols = if line { 1 } else { 2 };
        if let Some(k) = draw_choices(ui, &choices, right, done.is_some(), heard, cols) {
            self.quiz_pick(k);
        }
        ui.add_space(16.0);
        self.quiz_foot(ui, acts, &track, step, tries, at + 1 == n);
    }

    /// Soruların şeridi: bilinenler yeşil, bilinemeyenler kırmızı. Cevaplanmışa tıklanınca sırası döner
    fn quiz_strip(&self, ui: &mut egui::Ui) -> Option<usize> {
        let p = theme::p();
        let g = &self.quiz.game;
        let front = g.front();
        // sonsuzda yalnızca son sorular
        let n = match g.endless() {
            true => front.max(g.at) + 1,
            false => g.total,
        };
        let from = match n > STRIP {
            true => g.at.saturating_sub(STRIP / 2).min(n - STRIP),
            false => 0,
        };
        let n = (n - from).min(STRIP);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
        let gap = if n > 24 { 3.0 } else { 5.0 };
        let w = ((r.width() + gap) / n.max(1) as f32 - gap).min(60.0);
        let mut picked = None;
        for k in 0..n {
            let i = from + k;
            let b = Rect::from_min_size(
                pos2(r.left() + k as f32 * (w + gap), r.top()),
                vec2(w, r.height()),
            );
            let live = i <= front && i != g.at;
            let resp = ui.interact(b, ui.id().with(("quiz_strip", i)), Sense::click());
            let c = match g.rounds.get(i).map(|r| (r.done, r.failed)) {
                Some((Some(true), _)) => GREEN,
                Some((Some(false), _)) => RED,
                Some((_, true)) => p.faint,
                _ if i == front => p.secondary,
                _ => p.surface_hi,
            };
            let tall = if i == g.at { 8.0 } else { 4.0 } + if live && resp.hovered() { 2.0 } else { 0.0 };
            let bar = Rect::from_center_size(b.center(), vec2(w, tall));
            ui.painter().rect_filled(bar, tall / 2.0, c);
            if live
                && resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tf!("Soru {}", "Question {}", i + 1))
                    .clicked()
            {
                picked = Some(i);
            }
        }
        picked
    }

    /// Kapak (cevap belli olana dek gizli) ve kaç saniye dinlendiği
    pub(super) fn name_stage(
        &mut self,
        ui: &mut egui::Ui,
        track: &Track,
        step: usize,
        done: Option<bool>,
        ready: bool,
        sounding: Option<f64>,
    ) {
        let p = theme::p();
        let room = ui.ctx().screen_rect().height() - 568.0;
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
        let replay = !self.race.on; // yarışta bölüm baştan alınmaz
        let hit = ui.interact(tile, ui.id().with("quiz_tile"), Sense::click());
        let hit = if replay {
            hit.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("Yeniden dinle (Boşluk)", "Listen again (Space)"))
        } else {
            hit
        };
        if ready && replay && (hit.hovered() || sounding.is_none()) && done.is_none() {
            let c = tile.right_bottom() - vec2(26.0, 26.0);
            ui.painter().circle_filled(c, 19.0, p.text);
            let icon = Rect::from_center_size(c + vec2(1.5, 0.0), vec2(15.0, 15.0));
            icons::paint(ui.painter(), Icon::Play, icon, p.bg);
        }
        ui.painter()
            .rect_stroke(tile, rad, Stroke::new(1.0_f32, p.outline));
        if hit.clicked() && replay {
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
        } else if !self.race.on {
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
    }

    /// Alttaki düğmeler: daha uzun dinle, bilemedim, sıradaki
    fn quiz_foot(
        &mut self,
        ui: &mut egui::Ui,
        acts: &mut Vec<Act>,
        track: &Track,
        step: usize,
        tries: usize,
        last: bool,
    ) {
        let p = theme::p();
        let (done, ready, line) = match self.quiz.game.round() {
            Some(r) => (r.done, r.clip.is_some(), r.cut.is_some()),
            None => return,
        };
        let at = self.quiz.game.at;
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let middle =
                    |ui: &mut egui::Ui, w: f32| ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                let prev = |ui: &mut egui::Ui| {
                    at > 0
                        && widgets::pill(ui, t!("Önceki", "Previous"), false)
                            .on_hover_text(t!("Önceki soruya dön (←)", "Back to the previous question (←)"))
                            .clicked()
                };
                let wide = if at > 0 { 80.0 } else { 0.0 };
                if done.is_some() {
                    middle(ui, 330.0 + wide);
                    if prev(ui) {
                        self.quiz_go(at - 1);
                    }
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
                } else if line {
                    middle(ui, 300.0 + wide);
                    if prev(ui) {
                        self.quiz_go(at - 1);
                    }
                    if widgets::pill(ui, t!("Yeniden dinle", "Listen again"), false)
                        .on_hover_text(t!("Boşluk", "Space"))
                        .clicked()
                    {
                        self.quiz_play();
                    }
                    if widgets::pill(ui, t!("Bilemedim", "I give up"), false)
                        .on_hover_text(t!("Enter", "Enter"))
                        .clicked()
                    {
                        self.quiz_longer();
                    }
                    let text = tf!(
                        "bilirsen {} puan",
                        "{} points if right",
                        LINE_POINTS[tries.min(2)]
                    );
                    ui.label(RichText::new(text).size(13.0).color(p.secondary));
                } else {
                    middle(ui, 250.0 + wide);
                    if prev(ui) {
                        self.quiz_go(at - 1);
                    }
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

    /// Sözü tamamla: kapak, şarkının adı ve söylendikçe yanan satırlar; sonuncusu boş
    pub(super) fn line_stage(&mut self, ui: &mut egui::Ui, sounding: Option<f64>) {
        let p = theme::p();
        let Some(r) = self.quiz.game.round() else { return };
        let Some(cut) = &r.cut else { return };
        let (track, done) = (r.track.clone(), r.done);
        let answer = r.choices[r.right].title.clone();
        // dururken hepsi okunmuş sayılır
        let now = sounding.unwrap_or(f64::MAX);
        let skip = cut.before.len().saturating_sub(3);
        let before: Vec<(f64, String)> = cut.before[skip..].to_vec();
        let frac = sounding
            .filter(|_| done.is_none())
            .map(|s| (s / cut.at).clamp(0.0, 1.0) as f32);

        ui.horizontal(|ui| {
            let (art, resp) = ui.allocate_exact_size(vec2(54.0, 54.0), Sense::click());
            let tex = track.art_url("t120x120").and_then(|u| self.art_tex(&u));
            widgets::art(ui, art, tex, track.id, 2.0, false);
            if resp.hovered() {
                let rad = widgets::art_radius(art, 2.0);
                ui.painter().rect_filled(art, rad, Color32::from_black_alpha(120));
                let icon = Rect::from_center_size(art.center(), vec2(16.0, 16.0));
                icons::paint(ui.painter(), Icon::Play, icon, Color32::WHITE);
            }
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("Yeniden dinle (Boşluk)", "Listen again (Space)"))
                .clicked()
            {
                self.quiz_play();
            }
            ui.add_space(6.0);
            let w = ui.available_width();
            let (r, _) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
            let g = one_line(ui, track.title(), theme::bold(17.0), p.text, w);
            ui.painter().galley(r.min + vec2(0.0, 6.0), g, p.text);
            let g = one_line(ui, track.artist(), theme::regular(14.0), p.secondary, w);
            ui.painter().galley(r.min + vec2(0.0, 30.0), g, p.secondary);
        });
        ui.add_space(10.0);
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
        ui.painter().rect_filled(bar, 2.0, p.surface_hi);
        if let Some(f) = frac {
            let fill = Rect::from_min_size(bar.min, vec2(bar.width() * f, bar.height()));
            ui.painter().rect_filled(fill, 2.0, p.accent);
        }
        if sounding.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
        }
        ui.add_space(14.0);
        let size = if ui.ctx().screen_rect().height() > 700.0 {
            22.0
        } else {
            18.0
        };
        let lit = before.iter().rposition(|(at, _)| *at <= now);
        for (k, (_, text)) in before.iter().enumerate() {
            let c = match lit {
                Some(i) if i == k => p.text,
                Some(i) if k < i => p.secondary,
                _ => p.faint,
            };
            let g = ui
                .painter()
                .layout(text.clone(), theme::bold(size), c, ui.available_width());
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
            ui.painter().galley(r.min, g, c);
        }
        if done.is_some() {
            let c = theme::mix(GREEN, p.text, 0.25);
            let g = ui
                .painter()
                .layout(answer, theme::bold(size), c, ui.available_width());
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
            ui.painter().galley(r.min, g, c);
        } else {
            // boş kalan satır
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), size + 7.0), Sense::hover());
            let over = sounding.is_none();
            let pulse = (ui.input(|i| i.time) * 3.0).sin() as f32 * 0.5 + 0.5;
            let c = if over {
                theme::mix(p.faint, p.accent, 0.4 + 0.6 * pulse)
            } else {
                p.faint
            };
            let mut x = r.left();
            for w in [58.0, 34.0, 76.0, 46.0] {
                let word = Rect::from_min_size(pos2(x, r.bottom() - 7.0), vec2(w, 4.0));
                ui.painter().rect_filled(word, 2.0, c);
                x += w + 10.0;
            }
            if over {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
    }

    fn quiz_over(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let g = &self.quiz.game;
        let (score, right, n, streak) = (g.score, g.right(), g.total, g.best_streak);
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

/// Geri ve sorular arasında gezme okları: satırın başıyla hizalı; gidilecek yer yoksa soluk
fn step_arrow(ui: &mut egui::Ui, icon: Icon, size: f32, on: bool, tip: &str) -> bool {
    let p = theme::p();
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(vec2(size + 4.0, size + 14.0), sense);
    let at = Rect::from_center_size(r.center() - vec2(2.0, 0.0), vec2(size, size));
    let c = match (on, resp.hovered()) {
        (false, _) => p.surface_hi,
        (_, true) => p.text,
        _ => p.secondary,
    };
    icons::paint(ui.painter(), icon, at, c);
    on && resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

/// Dört şık; tıklananın sırası döner
fn draw_choices(
    ui: &mut egui::Ui,
    choices: &[(String, String, bool)],
    answer: usize,
    over: bool,
    heard: bool,
    cols: usize,
) -> Option<usize> {
    let p = theme::p();
    let gap = 10.0;
    let w = ui.available_width();
    let cols = if w > 520.0 { cols } else { 1 };
    let bw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
    let bh = if choices.iter().all(|c| c.1.is_empty()) {
        46.0
    } else {
        58.0
    };
    let rows = choices.len().div_ceil(cols);
    let area = vec2(w, rows as f32 * (bh + gap) - gap);
    let (r0, _) = ui.allocate_exact_size(area, Sense::hover());
    let mut picked = None;
    for (k, (title, sub, wrong)) in choices.iter().enumerate() {
        let min = r0.min + vec2((k % cols) as f32 * (bw + gap), (k / cols) as f32 * (bh + gap));
        let r = Rect::from_min_size(min, vec2(bw, bh));
        let right = over && k == answer;
        let live = heard && !over && !wrong;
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
        let dim = over && !right || *wrong || !heard;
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
        let (x, tw) = (r.left() + 48.0, r.width() - 62.0);
        let g = one_line(ui, title, theme::bold(14.0), fg, tw);
        if sub.is_empty() {
            let y = r.center().y - g.size().y / 2.0;
            ui.painter().galley(pos2(x, y), g, fg);
        } else {
            ui.painter().galley(pos2(x, r.top() + 11.0), g, fg);
            let g = one_line(ui, sub, theme::regular(12.5), p.secondary, tw);
            ui.painter().galley(pos2(x, r.top() + 31.0), g, p.secondary);
        }
        if live && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            picked = Some(k);
        }
    }
    picked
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
        let g = Game::new(Kind::Name, pool(25), 10, &mut rng);
        assert_eq!((g.rounds.len(), g.spare.len()), (10, 15));
        for r in &g.rounds {
            let names: std::collections::HashSet<&str> = r.choices.iter().map(|c| c.title.as_str()).collect();
            assert!(names.len() == 4 && r.choices[r.right].title == r.track.title());
        }
        // cevap hep aynı yerde durmaz
        assert!(g.rounds.iter().any(|r| r.right != g.rounds[0].right));
        assert_eq!(Game::new(Kind::Name, pool(4), 50, &mut rng).rounds.len(), 4);
    }

    #[test]
    fn endless_games_never_run_out_or_repeat_soon() {
        let mut rng = 11;
        let mut g = Game::new(Kind::Name, pool(12), 0, &mut rng);
        assert!(g.endless());
        for at in 0..60 {
            g.at = at;
            g.grow(&mut rng);
            g.rounds[at].done = Some(at % 3 > 0);
        }
        let ids: Vec<u64> = g.rounds.iter().map(|r| r.track.id).collect();
        assert!(ids.len() >= 60);
        // yeniden karılınca da son altı şarkıdan biri gelmez
        for (i, id) in ids.iter().enumerate() {
            assert!(!ids[i.saturating_sub(6)..i].contains(id), "{i}: {ids:?}");
        }
        assert_eq!(g.front(), 60);
    }

    #[test]
    fn only_answered_questions_can_be_revisited() {
        let mut rng = 5;
        let mut g = Game::new(Kind::Name, pool(20), 20, &mut rng);
        assert_eq!(g.front(), 0);
        for i in 0..7 {
            g.at = i;
            g.rounds[i].heard = true;
            g.pick(g.rounds[i].right);
        }
        assert_eq!((g.front(), g.score, g.score_of(3)), (7, 700, 300));
        g.rounds[7].failed = true; // sesi gelmeyen de geçilmiştir
        assert_eq!(g.front(), 8);
        // dönülen soruda yeniden puan alınmaz
        g.at = 2;
        assert_eq!(g.pick(g.rounds[2].right), None);
        assert_eq!(g.score, 700);
    }

    #[test]
    fn points_drop_with_every_mistake() {
        let mut rng = 3;
        let mut g = Game::new(Kind::Name, pool(12), 10, &mut rng);
        let answer = |g: &Game| g.round().unwrap().right;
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
