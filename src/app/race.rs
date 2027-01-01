//! Rust, app/race.rs, telefonla bilmece yarışı — soru bilgisayarda çalar, herkes kendi telefonundan (isteyen bu
//! bilgisayardan) cevap verir; hızlı bilen çok puan alır. Telefon sayfası assets/race.html, kapısı phone.rs

use super::pages::Act;
use super::quiz::{Kind, Stage, GREEN};
use super::widgets::{self, one_line};
use super::{App, View};
use crate::highlight;
use crate::icons::{self, Icon};
use crate::theme;
use crate::util::next_rand;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Modifiers, Rect, RichText, Sense, Stroke};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Cevap süresi
const TIME_NAME: Duration = Duration::from_secs(20);
const TIME_LINE: Duration = Duration::from_secs(14);
/// Sonuç ekranda bu kadar durur
const SHOW: Duration = Duration::from_secs(8);
/// Bu bilgisayardan oynayan
const ME: u32 = 0;
/// A, B, C, D şıkları; telefondaki düğmelerle aynı
pub(super) const INKS: [Color32; 4] = [
    Color32::from_rgb(217, 67, 75),
    Color32::from_rgb(59, 98, 214),
    Color32::from_rgb(194, 120, 3),
    Color32::from_rgb(43, 145, 87),
];

#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum Step {
    #[default]
    Lobby,
    Ask,
    Shown,
    Over,
}

#[derive(Clone, Default)]
struct Player {
    id: u32,
    name: String,
    score: u32,
    /// üst üste kaç soru bildi
    row: u32,
    /// son sorudan aldığı puan ve bilip bilmediği (cevap vermediyse None)
    gain: u32,
    right: Option<bool>,
}

#[derive(Default)]
pub(super) struct Race {
    pub on: bool,
    step: Step,
    /// bu bilgisayardan oynanmasın
    only_phones: bool,
    players: Vec<Player>,
    /// cevap verilebilen an
    from: Option<Instant>,
    /// oyuncu, şık, kaç saniyede
    given: Vec<(u32, usize, f32)>,
    shown: Option<Instant>,
    /// telefonlara en son ne zaman gönderildi
    told: Option<Instant>,
}

/// Doğru cevabın puanı: hemen bilen 1000, son anda bilen 400; seri sürdükçe biraz artar
fn points(secs: f32, limit: f32, row: u32) -> u32 {
    let late = (secs / limit.max(0.1)).clamp(0.0, 1.0);
    (1000.0 - 600.0 * late).round() as u32 + row.min(4) * 50
}

impl Race {
    /// Puana göre sıralı; eşit puanlılar aynı sırada
    fn table(&self) -> Vec<(usize, &Player)> {
        let mut v: Vec<&Player> = self.players.iter().collect();
        v.sort_by(|a, b| b.score.cmp(&a.score).then(a.id.cmp(&b.id)));
        v.iter()
            .map(|p| (1 + v.iter().filter(|x| x.score > p.score).count(), *p))
            .collect()
    }

    fn name(&self, want: &str) -> String {
        let taken = |n: &str| self.players.iter().any(|p| p.name.eq_ignore_ascii_case(n));
        let mut name = want.to_owned();
        let mut k = 2;
        while taken(&name) {
            name = format!("{want} {k}");
            k += 1;
        }
        name
    }

    /// Cevaplar toplandı: puanları ver
    fn settle(&mut self, right: usize, limit: Duration) {
        for p in &mut self.players {
            let answer = self.given.iter().find(|g| g.0 == p.id);
            p.right = answer.map(|g| g.1 == right);
            p.gain = match answer {
                Some((_, k, secs)) if *k == right => points(*secs, limit.as_secs_f32(), p.row),
                _ => 0,
            };
            p.score += p.gain;
            p.row = if p.right == Some(true) { p.row + 1 } else { 0 };
        }
    }
}

impl App {
    /// Karekodlu bekleme ekranı
    pub(super) fn race_open(&mut self) {
        self.race = Race {
            on: true,
            only_phones: self.race.only_phones,
            ..Race::default()
        };
        self.quiz.stage = Stage::Race;
        self.quiz.seq += 1;
        self.quiz.resume |= self.pstat.active && !self.pstat.paused;
        self.player.pause();
        self.race_me();
        self.race_publish();
    }

    /// Yarış kartından: ayar sayfasını atlayıp karekodu göster
    pub(super) fn open_race(&mut self) {
        self.open_quiz();
        if self.race.on {
            return;
        }
        let enough = |s: &Self| s.quiz_pool(s.quiz.source).len() >= 4;
        if !enough(self) {
            self.quiz.source = super::quiz::Source::History;
        }
        if enough(self) {
            self.race_open();
        } else {
            self.quiz.source = super::quiz::Source::Likes;
            self.quiz.stage = Stage::Setup;
        }
    }

    pub(super) fn race_close(&mut self) {
        let only_phones = self.race.only_phones;
        self.race = Race {
            only_phones,
            ..Race::default()
        };
        self.player.peek_stop();
        self.quiz.seq += 1;
        self.quiz.stage = Stage::Setup;
    }

    /// Geri: sorudan sonuca (cevap yoksa karekoda), sonuçtan karekoda, oradan ayarlara
    pub(super) fn race_back(&mut self) {
        let played = self.race.players.iter().any(|p| p.right.is_some() || p.score > 0);
        match self.race.step {
            Step::Lobby => return self.race_close(),
            Step::Ask | Step::Shown if played => self.race_end(),
            _ => {
                self.player.peek_stop();
                self.race.step = Step::Lobby;
            }
        }
        self.race_publish();
    }

    /// Kürsüye geç
    fn race_end(&mut self) {
        self.player.peek_stop();
        self.race.step = Step::Over;
        self.race.shown = Some(Instant::now());
    }

    /// Bu bilgisayardaki oyuncuyu ekle ya da çıkar
    fn race_me(&mut self) {
        self.race.players.retain(|p| p.id != ME);
        if !self.race.only_phones {
            let me = Player {
                id: ME,
                name: self.race.name(t!("Ev sahibi", "Host")),
                ..Player::default()
            };
            self.race.players.insert(0, me);
        }
    }

    pub(super) fn race_joined(&mut self, id: u32, name: String) {
        if !self.race.on {
            return;
        }
        if let Some(i) = self.race.players.iter().position(|p| p.id == id) {
            // yeniden bağlandı; adını değiştirmiş olabilir
            if self.race.players[i].name != name {
                self.race.players[i].name = String::new();
                self.race.players[i].name = self.race.name(&name);
            }
        } else {
            let name = self.race.name(&name);
            self.race.players.push(Player {
                id,
                name,
                ..Player::default()
            });
        }
        self.race_publish();
    }

    /// `q`: 1'den başlayan soru sırası
    pub(super) fn race_answer(&mut self, id: u32, q: usize, k: usize, at: Instant) {
        let limit = self.race_limit();
        let r = &mut self.race;
        let Some(from) = r
            .from
            .filter(|_| r.step == Step::Ask && q == self.quiz.game.at + 1)
        else {
            return;
        };
        let early = at + Duration::from_millis(300) < from;
        let secs = at.saturating_duration_since(from);
        let known = r.players.iter().any(|p| p.id == id);
        if early || k > 3 || !known || secs > limit || r.given.iter().any(|g| g.0 == id) {
            return;
        }
        r.given.push((id, k, secs.as_secs_f32()));
    }

    fn race_limit(&self) -> Duration {
        match self.quiz.kind {
            Kind::Name => TIME_NAME,
            Kind::Line => TIME_LINE,
        }
    }

    fn race_start(&mut self) {
        let pool = self.quiz_pool(self.quiz.source);
        if pool.len() < 4 || self.race.players.is_empty() {
            return;
        }
        for p in &mut self.race.players {
            (p.score, p.row, p.gain, p.right) = (0, 0, 0, None);
        }
        self.quiz_new_game(pool);
        self.race.step = Step::Ask;
        self.race_wait();
    }

    /// Sıradaki soru: sesi hazır olunca başlar (bkz. `tick_race`)
    fn race_wait(&mut self) {
        let r = &mut self.race;
        r.from = None;
        r.shown = None;
        r.given.clear();
        self.quiz_ahead();
        self.race_publish();
    }

    fn race_ask(&mut self) {
        let Some(r) = self.quiz.game.round() else { return };
        let wait = r.cut.as_ref().map_or(0.25, |c| c.at + 0.1);
        self.quiz_play();
        self.race.from = Some(Instant::now() + Duration::from_secs_f64(wait));
        self.race_publish();
    }

    fn race_show(&mut self) {
        let limit = self.race_limit();
        let Some(r) = self.quiz.game.round_mut() else {
            return;
        };
        r.done = Some(true);
        let (right, line) = (r.right, r.cut.is_some());
        self.race.settle(right, limit);
        self.race.step = Step::Shown;
        self.race.shown = Some(Instant::now());
        // şarkı hâlâ çalıyorsa kesilmesin; sözü tamamlada söylenen satır duyulur
        if line || self.pstat.peek.is_none() {
            self.quiz_play();
        }
        self.race_publish();
    }

    fn race_next(&mut self) {
        self.player.peek_stop();
        self.quiz.game.at += 1;
        if self.quiz.game.at < self.quiz.game.total {
            self.race.step = Step::Ask;
            self.race_wait();
        } else {
            self.race_end();
            self.race_publish();
        }
    }

    /// Her karede: süre, sıradaki soru, kapanış
    pub(super) fn tick_race(&mut self) {
        if !self.race.on {
            return;
        }
        if self.page.view != View::Quiz || self.quiz.stage != Stage::Race || self.jam.active() {
            self.race_close();
            return;
        }
        let limit = self.race_limit();
        match self.race.step {
            Step::Ask => match self.race.from {
                None => {
                    let g = &self.quiz.game;
                    let state = g.round().map(|r| (r.clip.is_some(), r.failed));
                    match state {
                        Some((true, _)) => self.race_ask(),
                        // sesi alınamadı
                        Some((_, true)) => self.race_next(),
                        None if g.total == 0 || g.at >= g.total => {
                            if g.at == 0 {
                                self.race_close();
                                self.quiz.wordless = true;
                            } else {
                                self.quiz.game.at = self.quiz.game.at.saturating_sub(1);
                                self.race_next();
                            }
                        }
                        _ => {}
                    }
                }
                Some(from) => {
                    let all = self.race.given.len() >= self.race.players.len();
                    // ağdan gelen son cevaplar için azıcık pay
                    let over = Instant::now() > from + limit + Duration::from_millis(400);
                    if all && Instant::now() > from || over {
                        self.race_show();
                    } else if self
                        .race
                        .told
                        .is_some_and(|t| t.elapsed() > Duration::from_secs(4))
                    {
                        // sayfayı yenileyen telefon kalan süreyi doğru görsün
                        self.race_publish();
                    }
                }
            },
            Step::Shown if self.race.shown.is_some_and(|t| t.elapsed() > SHOW) => self.race_next(),
            _ => {}
        }
        self.ctx.request_repaint_after(Duration::from_millis(50));
    }

    fn race_state(&self) -> Value {
        let r = &self.race;
        let g = &self.quiz.game;
        let asked = r.from.is_some();
        let step = match r.step {
            Step::Lobby => "lobby",
            Step::Ask if !asked => "wait",
            Step::Ask => "ask",
            Step::Shown => "shown",
            Step::Over => "over",
        };
        let shown = r.step == Step::Shown;
        let players: Vec<Value> = r
            .table()
            .into_iter()
            .map(|(place, p)| {
                let ok = p.right.filter(|_| shown);
                json!({ "id": p.id, "n": p.name, "s": p.score, "g": p.gain, "r": place, "ok": ok })
            })
            .collect();
        // sonsuz yarışta toplam yazılmaz
        let n = if g.endless() { 0 } else { g.total };
        let mut v = json!({ "s": step, "p": players, "q": g.at + 1, "n": n });
        if let Some(q) = g.round().filter(|_| asked && r.step != Step::Over) {
            let of = |c: &super::quiz::Choice| json!({ "t": c.title, "a": c.sub });
            v["c"] = q.choices.iter().map(of).collect();
            if shown {
                v["right"] = json!(q.right);
            }
        }
        if let Some(from) = r.from.filter(|_| r.step == Step::Ask) {
            let now = Instant::now();
            v["in"] = json!(from.saturating_duration_since(now).as_millis() as u64);
            let gone = now.saturating_duration_since(from);
            v["left"] = json!(self.race_limit().saturating_sub(gone).as_millis() as u64);
        }
        v
    }

    pub(super) fn race_publish(&mut self) {
        self.race.told = Some(Instant::now());
        self.race_tell(&self.race_state());
    }

    /// 1-4 bu bilgisayarın cevabı, Enter ilerletir
    pub(super) fn race_keys(&mut self, ctx: &egui::Context) -> bool {
        if !self.race.on || !self.quiz.here {
            return false;
        }
        let act = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        for (k, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4]
            .into_iter()
            .enumerate()
        {
            if act(key) {
                self.race_answer(ME, self.quiz.game.at + 1, k, Instant::now());
                return true;
            }
        }
        if act(Key::Enter) {
            match self.race.step {
                Step::Lobby | Step::Over => self.race_start(),
                Step::Shown => self.race_next(),
                Step::Ask => {}
            }
            return true;
        }
        // boşluk alttaki müziği başlatmasın
        act(Key::Space)
    }

    // ---------- görünüm

    pub(super) fn race_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        match self.race.step {
            Step::Lobby => self.race_lobby(ui),
            Step::Over => self.race_over(ui, acts),
            _ => self.race_question(ui),
        }
    }

    fn race_lobby(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        ui.add_space(6.0);
        let text = t!(
            "Soru bu bilgisayarda çalar, herkes telefonundan cevap verir. Hızlı bilen çok puan alır.",
            "The question plays on this computer and everyone answers on their phone. Faster is worth more."
        );
        ui.label(RichText::new(text).size(14.0).color(p.secondary));
        ui.add_space(20.0);
        let Some((link, nets)) = self.race_link(false) else {
            let why = self.phone_error();
            let text = why.unwrap_or_else(|| t!("Ağ bağlantısı yok", "No network").to_owned());
            ui.label(RichText::new(text).color(p.secondary));
            return;
        };
        let w = ui.available_width();
        let side = (ui.ctx().screen_rect().height() - 400.0).clamp(200.0, 320.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.set_width(side);
                let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                self.draw_qr(ui.painter(), r, &link);
                ui.add_space(8.0);
                let shown = link.trim_start_matches("http://").split('#').next().unwrap_or("");
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(shown).size(12.5).color(p.secondary));
                    if nets > 1 {
                        let text = t!("Açılmıyorsa öteki ağı dene", "Not opening? Try the other network");
                        let l = egui::Label::new(RichText::new(text).size(12.5).color(p.accent));
                        let l = ui.add(l.sense(Sense::click()));
                        if l.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.race_link(true);
                        }
                    }
                });
            });
            ui.add_space(34.0);
            ui.vertical(|ui| {
                ui.set_width((w - side - 34.0).max(200.0));
                ui.spacing_mut().item_spacing.y = 4.0;
                for (n, text) in [
                    t!(
                        "Telefonlar bu bilgisayarla aynı Wi-Fi'de olsun",
                        "Put the phones on the same Wi-Fi"
                    ),
                    t!("Karekodu kamerayla okut", "Scan the code with the camera"),
                    t!("Adını yaz, katıl", "Type a name and join"),
                ]
                .into_iter()
                .enumerate()
                {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 12.0, p.surface_hi);
                        let n = (n + 1).to_string();
                        ui.painter()
                            .text(r.center(), Align2::CENTER_CENTER, n, theme::bold(13.0), p.text);
                        ui.add_space(8.0);
                        ui.label(RichText::new(text).size(14.5).color(p.text));
                    });
                }
                ui.add_space(16.0);
                let phones = self.race.players.iter().filter(|x| x.id != ME).count();
                let head = match phones {
                    0 => t!("Oyuncular bekleniyor…", "Waiting for players…").to_owned(),
                    n => tf!("{} telefon katıldı", "{} phones joined", n),
                };
                ui.label(RichText::new(head).font(theme::bold(15.0)).color(p.text));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for x in &self.race.players {
                        widgets::chip(ui, &x.name, x.id != ME);
                    }
                });
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    let mut me = !self.race.only_phones;
                    if widgets::toggle(ui, &mut me).clicked() {
                        self.race.only_phones = !me;
                        self.race_me();
                        self.race_publish();
                    }
                    ui.add_space(8.0);
                    let text = t!(
                        "Ben de bu bilgisayardan oynuyorum",
                        "I'm playing on this computer too"
                    );
                    ui.label(RichText::new(text).size(14.0).color(p.text));
                });
                ui.add_space(16.0);
                let text = t!("Kaç soru?", "How many questions?");
                ui.label(RichText::new(text).font(theme::bold(15.0)).color(p.text));
                ui.add_space(6.0);
                self.quiz_counts(ui);
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let ready = !self.race.players.is_empty();
                    ui.add_enabled_ui(ready, |ui| {
                        ui.spacing_mut().button_padding.x = 24.0;
                        if widgets::accent_button(ui, t!("Yarışı başlat", "Start the race")).clicked() {
                            self.race_start();
                        }
                    });
                    if widgets::pill(ui, t!("Vazgeç", "Cancel"), false).clicked() {
                        self.race_close();
                    }
                });
            });
        });
    }

    fn race_question(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let g = &self.quiz.game;
        let (at, n, endless) = (g.at, g.total, g.endless());
        let shown = self.race.step == Step::Shown;
        let limit = self.race_limit();
        let left = match self.race.from {
            Some(f) if !shown => {
                let gone = Instant::now().saturating_duration_since(f);
                Some(limit.saturating_sub(gone).as_secs_f32())
            }
            _ => None,
        };
        let open = self.race.from.is_some_and(|f| Instant::now() >= f);
        widgets::hrow(ui, 44.0, |ui| {
            let text = match endless {
                true => tf!("Soru {}", "Question {}", at + 1),
                false => tf!("Soru {} / {}", "Question {} of {}", at + 1, n),
            };
            ui.label(RichText::new(text).size(16.0).color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                if let Some(s) = left {
                    countdown(ui.painter(), r, s, limit.as_secs_f32());
                } else if shown && widgets::pill(ui, t!("Sıradaki (Enter)", "Next (Enter)"), false).clicked()
                {
                    self.race_next();
                }
            });
        });
        ui.add_space(6.0);
        let w = ui.available_width();
        let side = if w > 820.0 { 250.0 } else { 0.0 };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.set_width(w - side - if side > 0.0 { 30.0 } else { 0.0 });
                self.race_stage(ui, open, shown);
            });
            if side > 0.0 {
                ui.add_space(30.0);
                ui.vertical(|ui| {
                    ui.set_width(side);
                    self.race_table(ui, shown);
                });
            }
        });
        if side == 0.0 {
            ui.add_space(14.0);
            self.race_table(ui, shown);
        }
    }

    fn race_stage(&mut self, ui: &mut egui::Ui, open: bool, shown: bool) {
        let p = theme::p();
        let Some(r) = self.quiz.game.round().filter(|r| r.clip.is_some()) else {
            ui.add_space(110.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(28.0));
                ui.add_space(10.0);
                let text = t!("Hazır ol…", "Get ready…");
                ui.label(RichText::new(text).font(theme::bold(18.0)).color(p.text));
            });
            return;
        };
        let (track, right, line) = (r.track.clone(), r.right, r.cut.is_some());
        let done = shown.then_some(true);
        let start = r.clip.as_ref().map_or(0.0, |h| h.at);
        let choices: Vec<(String, String, bool)> = r
            .choices
            .iter()
            .map(|c| (c.title.clone(), c.sub.clone(), false))
            .collect();
        let sounding = self.pstat.peek.map(|(_, pos)| (pos - start).max(0.0));
        if line {
            self.line_stage(ui, sounding);
        } else {
            let step = super::quiz::STEPS.len() - 1;
            self.name_stage(
                ui,
                &track,
                step,
                done,
                true,
                sounding.map(|s| s.min(highlight::LEN)),
            );
        }
        ui.add_space(12.0);
        let mine = self.race.given.iter().find(|g| g.0 == ME).map(|g| g.1);
        let can = open && !shown && mine.is_none() && !self.race.only_phones;
        let (w, gap) = (ui.available_width(), 10.0);
        let cols = if line || w < 520.0 { 1 } else { 2 };
        let (bw, bh) = (
            (w - gap * (cols as f32 - 1.0)) / cols as f32,
            if line { 48.0 } else { 60.0 },
        );
        let rows = choices.len().div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (bh + gap) - gap), Sense::hover());
        let mut picked = None;
        for (k, (title, sub, _)) in choices.iter().enumerate() {
            let at = vec2((k % cols) as f32 * (bw + gap), (k / cols) as f32 * (bh + gap));
            let r = Rect::from_min_size(area.min + at, vec2(bw, bh));
            let resp = ui.interact(r, ui.id().with(("race_opt", k)), Sense::click());
            let (good, chosen) = (shown && k == right, mine == Some(k));
            let fade = if !open || shown && !good || mine.is_some() && !shown && !chosen {
                0.35
            } else {
                1.0
            };
            let ink = theme::mix(p.bg, INKS[k], fade);
            ui.painter().rect_filled(r, theme::r(4.0, 14.0), ink);
            if can && resp.hovered() {
                ui.painter()
                    .rect_filled(r, theme::r(4.0, 14.0), theme::film(Color32::WHITE, 22));
            }
            if good || chosen {
                let edge = if good {
                    Color32::WHITE
                } else {
                    theme::film(Color32::WHITE, 170)
                };
                ui.painter()
                    .rect_stroke(r.shrink(1.5), theme::r(4.0, 13.0), Stroke::new(3.0_f32, edge));
            }
            let fg = Color32::WHITE.gamma_multiply(if fade < 1.0 { 0.7 } else { 1.0 });
            let badge = pos2(r.left() + 29.0, r.center().y);
            ui.painter()
                .circle_filled(badge, 15.0, Color32::from_black_alpha(70));
            if good {
                let icon = Rect::from_center_size(badge, vec2(15.0, 15.0));
                icons::paint(ui.painter(), Icon::Check, icon, Color32::WHITE);
            } else {
                let letter = ["A", "B", "C", "D"][k];
                ui.painter()
                    .text(badge, Align2::CENTER_CENTER, letter, theme::bold(14.0), fg);
            }
            let (x, tw) = (r.left() + 54.0, r.width() - 68.0);
            let g = one_line(ui, title, theme::bold(15.0), fg, tw);
            if sub.is_empty() {
                let y = r.center().y - g.size().y / 2.0;
                ui.painter().galley(pos2(x, y), g, fg);
            } else {
                ui.painter().galley(pos2(x, r.top() + 11.0), g, fg);
                let g = one_line(ui, sub, theme::regular(13.0), fg, tw);
                ui.painter().galley(pos2(x, r.top() + 32.0), g, fg);
            }
            if can && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = Some(k);
            }
        }
        if let Some(k) = picked {
            self.race_answer(ME, self.quiz.game.at + 1, k, Instant::now());
        }
    }

    /// Puan tablosu: cevap verenin yanında işaret, soru bitince kazandığı puan
    fn race_table(&self, ui: &mut egui::Ui, shown: bool) {
        let p = theme::p();
        for (place, x) in self.race.table().into_iter().take(12) {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
            let row = r.shrink2(vec2(0.0, 2.0));
            let fill = match x.right.filter(|_| shown) {
                Some(true) => theme::mix(p.bg, GREEN, 0.35),
                _ => p.surface,
            };
            ui.painter().rect_filled(row, theme::r(3.0, 10.0), fill);
            let y = row.center().y;
            ui.painter().text(
                pos2(row.left() + 20.0, y),
                Align2::CENTER_CENTER,
                place.to_string(),
                theme::bold(13.0),
                p.secondary,
            );
            let given = self.race.given.iter().any(|g| g.0 == x.id);
            let tail = match (shown, given) {
                (true, _) if x.gain > 0 => format!("+{}", x.gain),
                (false, true) => "✓".to_owned(),
                _ => String::new(),
            };
            let score = ui.painter().text(
                pos2(row.right() - 12.0, y),
                Align2::RIGHT_CENTER,
                x.score.to_string(),
                theme::bold(14.0),
                p.text,
            );
            let mut right = score.left() - 8.0;
            if tail == "✓" {
                let c = Rect::from_center_size(pos2(right - 7.0, y), vec2(13.0, 13.0));
                icons::paint(ui.painter(), Icon::Check, c, GREEN);
                right -= 22.0;
            } else if !tail.is_empty() {
                let c = theme::mix(GREEN, p.text, 0.3);
                let t = ui
                    .painter()
                    .text(pos2(right, y), Align2::RIGHT_CENTER, tail, theme::bold(12.5), c);
                right = t.left() - 8.0;
            }
            let g = one_line(ui, &x.name, theme::bold(14.0), p.text, right - row.left() - 38.0);
            ui.painter()
                .galley(pos2(row.left() + 36.0, y - g.size().y / 2.0), g, p.text);
        }
    }

    fn race_over(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let table: Vec<(usize, Player)> = self
            .race
            .table()
            .into_iter()
            .map(|(n, x)| (n, x.clone()))
            .collect();
        let age = self.race.shown.map_or(9.0, |t| t.elapsed().as_secs_f32());
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            let text = match table.as_slice() {
                [(_, a), (_, b), ..] if a.score == b.score => t!("Berabere!", "It's a tie!").to_owned(),
                [(_, a), ..] => tf!("{} kazandı!", "{} wins!", a.name),
                [] => String::new(),
            };
            ui.label(RichText::new(text).font(theme::bold(30.0)).color(p.text));
        });
        ui.add_space(8.0);
        // kürsü: ortada birinci
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
        let bw = 128.0;
        for (slot, h, c) in [
            (1usize, 104.0, 0xb6c0cf),
            (0, 150.0, 0xf6c445),
            (2, 74.0, 0xd1864a),
        ] {
            let Some((_, x)) = table.get(slot) else { continue };
            let col = [1.0, 0.0, 2.0][slot];
            let grow = ((age - 0.25 * (2 - slot) as f32) / 0.5).clamp(0.0, 1.0);
            let grow = 1.0 - (1.0 - grow).powi(3);
            let x0 = area.center().x + (col - 1.5) * (bw + 10.0) + 5.0;
            let top = area.bottom() - h * grow;
            let r = Rect::from_min_max(pos2(x0, top), pos2(x0 + bw, area.bottom()));
            let c = theme::from_u32(c);
            widgets::shaded(ui.painter(), r, 10.0, |_, y| {
                theme::mix(c, theme::darken(c, 0.72), y)
            });
            if grow > 0.9 {
                ui.painter().text(
                    r.center_top() + vec2(0.0, 30.0),
                    Align2::CENTER_CENTER,
                    (slot + 1).to_string(),
                    theme::bold(34.0),
                    Color32::from_black_alpha(150),
                );
            }
            let g = one_line(ui, &x.name, theme::bold(16.0), p.text, bw);
            let at = pos2(r.center().x - g.size().x / 2.0, r.top() - 46.0);
            ui.painter().galley(at, g, p.text);
            ui.painter().text(
                pos2(r.center().x, r.top() - 15.0),
                Align2::CENTER_CENTER,
                tf!("{} puan", "{} points", x.score),
                theme::regular(13.5),
                p.secondary,
            );
        }
        if age < 6.0 {
            confetti(ui.painter(), ui.ctx().screen_rect(), age);
            ui.ctx().request_repaint();
        }
        ui.add_space(16.0);
        for (place, x) in table.iter().skip(3).take(12) {
            ui.vertical_centered(|ui| {
                let text = format!("{place}.  {}  ·  {}", x.name, x.score);
                ui.label(RichText::new(text).size(14.5).color(p.secondary));
            });
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.add_space(((ui.available_width() - 340.0) / 2.0).max(0.0));
            if widgets::accent_button(ui, t!("Yeniden yarış", "Race again")).clicked() {
                self.race_start();
            }
            if widgets::pill(ui, t!("Karekoda dön", "Back to the code"), false).clicked() {
                self.race.step = Step::Lobby;
                self.race_publish();
            }
            if widgets::pill(ui, t!("Bitir", "Finish"), false).clicked() {
                self.race_close();
            }
        });
        let tracks: Vec<crate::sc::Track> = self.quiz.game.tracks();
        if !tracks.is_empty() && self.race.on {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                let text = t!(
                    "Yarıştaki şarkıları listeye çevir",
                    "Turn the songs into a playlist"
                );
                let l =
                    egui::Label::new(RichText::new(text).size(13.0).color(p.secondary)).sense(Sense::click());
                if ui
                    .add(l)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    acts.push(Act::NewLocal(tracks));
                }
            });
        }
    }
}

/// Kalan süre: daralan halka ve saniye
fn countdown(q: &egui::Painter, r: Rect, secs: f32, limit: f32) {
    let p = theme::p();
    let c = r.center();
    let rad = r.width() / 2.0 - 4.0;
    q.circle_stroke(c, rad, Stroke::new(4.0_f32, p.surface_hi));
    let f = (secs / limit).clamp(0.0, 1.0);
    let color = if secs < 5.0 { INKS[0] } else { p.accent };
    let n = (64.0 * f).ceil() as usize;
    let pts: Vec<_> = (0..=n)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * f * i as f32 / n.max(1) as f32;
            c + vec2(a.cos(), a.sin()) * rad
        })
        .collect();
    if n > 0 {
        q.add(egui::Shape::line(pts, Stroke::new(4.0_f32, color)));
    }
    let text = (secs.ceil() as u32).to_string();
    q.text(c, Align2::CENTER_CENTER, text, theme::bold(15.0), p.text);
}

/// Kazanan için birkaç saniyelik konfeti
fn confetti(q: &egui::Painter, screen: Rect, t: f32) {
    let q = q.with_clip_rect(screen);
    let mut rng = 0x9e37_79b9u64;
    let mut unit = || (next_rand(&mut rng) % 10_000) as f32 / 10_000.0;
    for _ in 0..90 {
        let (x, delay, speed, sway) = (unit(), unit() * 1.6, 170.0 + unit() * 190.0, unit() * 6.3);
        let (size, tint) = (4.0 + unit() * 5.0, (unit() * 5.0) as usize);
        let age = t - delay;
        if age < 0.0 {
            continue;
        }
        let at = pos2(
            screen.left() + x * screen.width() + (age * 2.2 + sway).sin() * 26.0,
            screen.top() - 12.0 + age * speed,
        );
        let c = match tint {
            4 => Color32::from_rgb(246, 196, 69),
            k => INKS[k.min(3)],
        };
        let fade = (1.0 - (t - 4.5).max(0.0) / 1.5).clamp(0.0, 1.0);
        let flip = (age * 7.0 + sway).cos().abs().max(0.2);
        let r = Rect::from_center_size(at, vec2(size, size * 1.7 * flip));
        q.rect_filled(r, 1.0, c.gamma_multiply(fade));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn race(ids: &[u32]) -> Race {
        Race {
            players: ids
                .iter()
                .map(|id| Player {
                    id: *id,
                    name: format!("o{id}"),
                    ..Player::default()
                })
                .collect(),
            ..Race::default()
        }
    }

    #[test]
    fn faster_answers_and_streaks_are_worth_more() {
        assert_eq!((points(0.0, 20.0, 0), points(20.0, 20.0, 0)), (1000, 400));
        assert!(points(3.0, 20.0, 0) > points(6.0, 20.0, 0));
        assert_eq!(points(0.0, 20.0, 9), 1200);
        let mut r = race(&[1, 2, 3]);
        r.given = vec![(1, 2, 2.0), (2, 2, 10.0), (3, 0, 1.0)];
        r.settle(2, TIME_NAME);
        let got: Vec<_> = r.players.iter().map(|p| (p.gain, p.right, p.row)).collect();
        assert_eq!(
            got,
            [(940, Some(true), 1), (700, Some(true), 1), (0, Some(false), 0)]
        );
        // ikinci soru: biri cevap vermedi, serisi bitti
        r.given = vec![(2, 1, 0.0)];
        r.settle(1, TIME_NAME);
        assert_eq!((r.players[0].right, r.players[0].row), (None, 0));
        assert_eq!(r.players[1].score, 700 + 1050);
        let order: Vec<_> = r.table().iter().map(|(n, p)| (*n, p.id)).collect();
        assert_eq!(order, [(1, 2), (2, 1), (3, 3)]);
    }

    #[test]
    fn same_scores_share_a_place_and_names_stay_apart() {
        let mut r = race(&[1, 2, 3]);
        for (p, s) in r.players.iter_mut().zip([500, 900, 500]) {
            p.score = s;
        }
        let places: Vec<_> = r.table().iter().map(|x| x.0).collect();
        assert_eq!(places, [1, 2, 2]);
        r.players[0].name = "Ali".into();
        assert_eq!(r.name("ali"), "ali 2");
        assert_eq!(r.name("Ece"), "Ece");
    }
}
