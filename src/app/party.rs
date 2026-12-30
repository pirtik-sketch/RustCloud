//! Rust, app/party.rs, yılbaşı gecesi — son saatte geri sayım, gece yarısı önde havai fişek gösterisi ve "Mutlu yıllar",
//! ardından özet kartı; sabaha dek arkada tek tük fişekler. Çizelge newyear.rs'te, çizim scene/fireworks.rs'te.

use super::{widgets, App};
use crate::newyear::{self, Phase};
use crate::scene::fireworks::{self, Sky};
use crate::stats;
use crate::theme;
use crate::util::thousands;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Id, LayerId, Margin, Order, Painter, Rect, RichText,
};
use std::time::{Duration, Instant};

/// Prova gece yarısından bu kadar önce başlar
const REHEARSAL: f64 = 5.6;
/// Roketler gösterinin bu saniyesine kadar çıkar, sonra perde açılır
const ROCKETS: f32 = 17.0;
/// Özet kartı bu saniyede gelir, dokunulmazsa bu saniyede gider
const CARD: (f32, f32) = (5.0, 75.0);

struct Show {
    since: Instant,
    /// girilen yıl
    year: i64,
    /// geçen yılın dakikaları; kayıt yoksa kartta özet düğmesi olmaz
    minutes: Option<u64>,
    /// gösteri sürerken pencereye bakıldı
    watched: bool,
    closed: bool,
}

#[derive(Default)]
pub(super) struct Party {
    /// provada gerçek saate eklenen fark
    shift: Option<f64>,
    show: Option<Show>,
    /// müziğin vuruşuyla patlayanlar
    beats: Vec<(Instant, u32)>,
    level: f32,
}

/// Bir şeyin belirip kaybolması: `a`da gelir, `b`de gider
fn span(t: f32, a: f32, b: f32, ease: f32) -> f32 {
    let k = ((t - a) / ease).min((b - t) / ease).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

impl App {
    fn party_phase(&self) -> Option<(i64, Phase)> {
        if self.party.shift.is_none() && !self.settings.new_year {
            return None;
        }
        newyear::phase(stats::local_now() + self.party.shift.unwrap_or(0.0))
    }

    /// Ayarlardan ve arama kutusundan: geceyi birkaç saniye öncesinden başlat
    pub(super) fn rehearse_new_year(&mut self) {
        let real = stats::local_now();
        let start = newyear::start_of(newyear::rehearsal_year(real));
        self.party.shift = Some(start - REHEARSAL - real);
        self.party.show = None;
    }

    /// Öndeki gösteri sürüyor (kart dahil)
    pub(super) fn party_on(&self) -> bool {
        self.party.show.is_some()
            || matches!(self.party_phase(), Some((_, Phase::Countdown(s))) if s <= newyear::LAST + 1.0)
    }

    /// Ekranın tazelenme aralığı; yılbaşı gecesi değilse None
    pub(super) fn party_pace(&self) -> Option<Duration> {
        if self.party_on() {
            return Some(Duration::from_millis(16));
        }
        match self.party_phase()?.1 {
            Phase::Countdown(_) => Some(Duration::from_millis(250)),
            Phase::FirstDay(t) => {
                (newyear::night_gap(t).is_some() && self.party_lively()).then_some(Duration::from_millis(33))
            }
        }
    }

    /// Arkadaki fişekler de manzara gibi: hareket kapalıyken ve pencere arkadayken yok
    fn party_lively(&self) -> bool {
        self.settings.ambient_motion && self.was_focused
    }

    pub(super) fn tick_party(&mut self) {
        let phase = self.party_phase();
        let Some((year, phase)) = phase else {
            self.party.show = None;
            self.party.shift = None;
            return;
        };
        if self.waker.ringing() {
            return; // çalar saat kapanınca kutlarız
        }
        let rehearsal = self.party.shift.is_some();
        if let (None, Phase::FirstDay(since)) = (&self.party.show, phase) {
            // tam gece yarısı pencere arkada da olsa başlar; sonradan, ilk bakışta baştan oynar
            let sharp = since < 20.0;
            let due = rehearsal || self.settings.new_year_seen < year;
            if due && (sharp || self.was_focused) {
                let late = if sharp { since } else { 0.0 };
                let now = Instant::now();
                let last = stats::recap(&stats::load(), year - 1, stats::local_offset());
                self.party.show = Some(Show {
                    since: now.checked_sub(Duration::from_secs_f64(late)).unwrap_or(now),
                    year,
                    minutes: last.map(|r| r.minutes()).filter(|m| *m > 0),
                    watched: false,
                    closed: false,
                });
            }
        }
        let big = !self.mini && self.pill.is_none();
        let focused = self.was_focused;
        let Some(s) = &mut self.party.show else { return };
        s.watched |= big && focused;
        let t = s.since.elapsed().as_secs_f32();
        if (s.closed && t > 0.3) || t > CARD.1 {
            let (watched, year) = (s.watched, s.year);
            self.party.show = None;
            if rehearsal {
                self.party.shift = None;
            } else if watched {
                self.settings.new_year_seen = year;
                self.save_settings();
            }
            return;
        }
        self.party_beats();
    }

    /// Bas vuruşunda bir fişek daha
    fn party_beats(&mut self) {
        let now = Instant::now();
        self.party
            .beats
            .retain(|b| now.duration_since(b.0).as_secs_f32() < fireworks::BURST_LIFE);
        let playing = self.is_playing();
        let n = self.viz_bands.len().clamp(1, 5);
        let bass = self.viz_bands.iter().take(n).sum::<f32>() / n as f32;
        let p = &mut self.party;
        let rest = p
            .beats
            .last()
            .map_or(9.0, |b| now.duration_since(b.0).as_secs_f32());
        if playing && bass > p.level * 1.25 + 0.06 && rest > 0.34 && p.beats.len() < 6 {
            let seed = 5_000 + (stats::local_now() * 10.0 % 100_000.0) as u32;
            p.beats.push((now, seed));
        }
        p.level += (bass - p.level) * 0.07;
    }

    /// Geceden sabaha arkada, sayfaların altında
    pub(super) fn party_sky(&self, ctx: &egui::Context) {
        let Some((_, Phase::FirstDay(since))) = self.party_phase() else {
            return;
        };
        let front = |s: &Show| s.since.elapsed().as_secs_f32() < ROCKETS;
        if self.party.show.as_ref().is_some_and(front) || !self.party_lively() {
            return;
        }
        let Some(gap) = newyear::night_gap(since) else {
            return;
        };
        let r = ctx.screen_rect();
        if r.height() < 300.0 {
            return;
        }
        let sky = Sky {
            rect: r,
            floor: r.bottom() - super::playerbar::bar_h(),
            dark: theme::p().dark,
            power: 0.8,
        };
        let p = ctx.layer_painter(LayerId::background());
        sky.show(&p, since as f32, gap, f32::MAX, 77);
    }

    /// Her şeyin önünde: geri sayım, gösteri, kart
    pub(super) fn party_view(&mut self, ctx: &egui::Context) {
        let Some((year, phase)) = self.party_phase() else {
            return;
        };
        let r = ctx.screen_rect();
        // açılır pencereler ve kart bunun üstünde kalır
        let p = ctx.layer_painter(LayerId::new(Order::Middle, Id::new("party")));
        match phase {
            Phase::Countdown(left) => countdown(&p, r, left),
            Phase::FirstDay(_) => {
                let Some(s) = &self.party.show else { return };
                let t = s.since.elapsed().as_secs_f32();
                if r.height() < 300.0 {
                    fireworks::confetti(&p, r, t, 9.0);
                    return;
                }
                let name = self.me.as_ref().map(|m| m.username.as_str());
                stage(&p, r, t, year, name, &self.party.beats);
                self.party_card(ctx, t);
            }
        }
    }

    fn party_card(&mut self, ctx: &egui::Context, t: f32) {
        let Some(s) = &self.party.show else { return };
        let (year, minutes) = (s.year, s.minutes);
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut recap = false;
        let k = span(t, CARD.0, CARD.1, 0.7);
        if k > 0.0 {
            let p = theme::p();
            let lift = -super::playerbar::bar_h() - 26.0 + (1.0 - k) * 40.0;
            egui::Area::new(Id::new("party_card"))
                .anchor(Align2::CENTER_BOTTOM, vec2(0.0, lift))
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    ui.set_opacity(k);
                    widgets::popup_frame()
                        .inner_margin(Margin::symmetric(22.0, 16.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 18.0;
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    let (big, small) = match minutes {
                                        Some(m) => (
                                            tf!("{} özetin hazır", "Your {} is ready", year - 1),
                                            tf!(
                                                "Bütün yıl {} dakika müzik dinledin",
                                                "You played {} minutes of music this year",
                                                thousands(m)
                                            ),
                                        ),
                                        None => (
                                            tf!("{} sana güzel gelsin", "Here's to a lovely {}", year),
                                            t!("İlk şarkısını sen seç", "You get to pick its first song")
                                                .to_owned(),
                                        ),
                                    };
                                    ui.label(RichText::new(big).font(theme::bold(17.0)).color(p.text));
                                    ui.label(RichText::new(small).size(13.0).color(p.secondary));
                                });
                                if minutes.is_some()
                                    && widgets::accent_button(ui, t!("Özeti aç", "Open it")).clicked()
                                {
                                    recap = true;
                                }
                                close |= widgets::pill(ui, t!("Kapat", "Close"), false).clicked();
                            });
                        });
                });
        }
        if let Some(s) = &mut self.party.show {
            s.closed |= close || recap;
        }
        if recap {
            self.close_now();
            self.open_recap(Some(year - 1));
        }
    }

    /// Ana sayfada son saatin şeridi
    pub(super) fn new_year_strip(&mut self, ui: &mut egui::Ui) {
        let Some((year, Phase::Countdown(left))) = self.party_phase() else {
            return;
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), egui::Sense::hover());
        let (a, b) = (Color32::from_rgb(34, 24, 74), Color32::from_rgb(132, 40, 104));
        widgets::dgradient(ui.painter(), r, a, b);
        // şeridin içinde küçük bir gösteri
        let clip = ui.painter().with_clip_rect(r);
        let sky = Sky {
            rect: r.expand2(vec2(0.0, 60.0)),
            floor: r.bottom() + 40.0,
            dark: true,
            power: 0.55,
        };
        if self.party_lively() {
            sky.show(&clip, (newyear::COUNTDOWN - left) as f32, 1.7, f32::MAX, 13);
        }
        ui.painter().text(
            pos2(r.left() + 22.0, r.center().y),
            Align2::LEFT_CENTER,
            tf!("{} geliyor", "{} is coming", year),
            theme::bold(20.0),
            Color32::WHITE,
        );
        ui.painter().text(
            pos2(r.right() - 24.0, r.center().y),
            Align2::RIGHT_CENTER,
            newyear::left_text(left),
            theme::bold(30.0),
            Color32::from_rgb(255, 220, 150),
        );
        ui.add_space(24.0);
    }
}

/// Sahneyi karartan perde: ışıklar açık temada da görünsün
fn dim(p: &Painter, r: Rect, k: f32) {
    if k > 0.0 {
        let top = Color32::from_rgb(6, 8, 26);
        let foot = Color32::from_rgb(30, 14, 46);
        let a = (k * 205.0) as u8;
        widgets::vgradient(p, r, theme::film(top, a), theme::film(foot, a));
    }
}

fn countdown(p: &Painter, r: Rect, left: f64) {
    if r.height() < 300.0 {
        return;
    }
    if left > newyear::LAST {
        // son dakika: üstte küçük kapsül
        if left <= 60.0 {
            let text = tf!(
                "Yeni yıla {} saniye",
                "{} seconds to go",
                newyear::left_text(left)
            );
            let g = p.layout_no_wrap(text, theme::bold(17.0), Color32::WHITE);
            let k = (((60.0 - left) / 0.6) as f32).clamp(0.0, 1.0);
            let c = pos2(r.center().x, r.top() + 84.0);
            let cap = Rect::from_center_size(c, g.size() + vec2(40.0, 18.0));
            p.rect_filled(
                cap,
                cap.height() / 2.0,
                theme::film(Color32::from_rgb(30, 20, 66), (k * 235.0) as u8),
            );
            p.galley_with_override_text_color(
                cap.center() - g.size() / 2.0,
                g,
                theme::fade(Color32::WHITE, k),
            );
        }
        return;
    }
    dim(p, r, ((newyear::LAST - left) / 2.5).min(1.0) as f32);
    let n = left.ceil().max(1.0);
    let age = (n - left) as f32;
    let h = (r.height() * 0.34).min(r.width() * 0.3);
    fireworks::number(p, &format!("{n:.0}"), r.center() - vec2(0.0, 30.0), h, age, 0.12);
}

/// Harfleri tek tek düşen başlık
fn headline(p: &Painter, text: &str, center: egui::Pos2, font: &FontId, t: f32, out: f32) {
    let glyphs: Vec<(char, f32)> = p.ctx().fonts(|f| {
        text.chars()
            .map(|c| (c, f.glyph_width(font, c)))
            .collect::<Vec<_>>()
    });
    let w: f32 = glyphs.iter().map(|g| g.1).sum();
    let mut x = center.x - w / 2.0;
    for (i, (c, gw)) in glyphs.into_iter().enumerate() {
        let k = ((t - i as f32 * 0.055) / 0.45).clamp(0.0, 1.0);
        let k = 1.0 - (1.0 - k).powi(3);
        if k > 0.0 && c != ' ' {
            let at = pos2(x, center.y - (1.0 - k) * 26.0);
            let a = k * out;
            for (d, col) in [
                (2.5, theme::film(Color32::BLACK, (a * 110.0) as u8)),
                (0.0, theme::fade(Color32::from_rgb(255, 246, 226), a)),
            ] {
                p.text(at + vec2(0.0, d), Align2::LEFT_CENTER, c, font.clone(), col);
            }
        }
        x += gw;
    }
}

/// Gösterinin kendisi; `t`: gece yarısından beri geçen saniye
fn stage(p: &Painter, r: Rect, t: f32, year: i64, name: Option<&str>, beats: &[(Instant, u32)]) {
    let show = newyear::SHOW as f32;
    if t > show {
        return;
    }
    dim(p, r, ((show - t) / 5.0).clamp(0.0, 1.0));
    if t < 0.5 {
        // gök hafifçe aydınlanır; gözü yoracak bir parlama değil
        let c = Color32::from_rgb(255, 226, 190);
        p.rect_filled(r, 0.0, theme::film(c, (46.0 * (1.0 - t / 0.5)) as u8));
    }
    let sky = Sky {
        rect: r,
        floor: r.bottom(),
        dark: true,
        power: 1.0,
    };
    // açılış: gökte art arda yedi patlama, sonra roketler
    for k in 0..7u32 {
        sky.burst(p, t - 0.04 - 0.16 * k as f32, 903 + k * 17);
    }
    sky.show(p, t - 0.9, 0.36, ROCKETS, 41);
    let now = Instant::now();
    for (since, seed) in beats {
        if t < ROCKETS + 2.0 {
            sky.burst(p, now.duration_since(*since).as_secs_f32(), *seed);
        }
    }
    let c = r.center();
    let h = (r.height() * 0.25).min(r.width() * 0.16);
    fireworks::number(p, &year.to_string(), c + vec2(0.0, h * 0.12), h, t, 11.0);
    let size = (r.width() * 0.05).clamp(26.0, 64.0).round();
    let text = match name.filter(|n| (1..=16).contains(&n.chars().count())) {
        Some(n) => tf!("Mutlu yıllar, {}!", "Happy New Year, {}!", n),
        None => t!("Mutlu yıllar!", "Happy New Year!").to_owned(),
    };
    headline(
        p,
        &text,
        c - vec2(0.0, h * 0.62 + size * 0.75),
        &theme::bold(size),
        t - 0.8,
        1.0 - ((t - 12.0) / 1.2).clamp(0.0, 1.0),
    );
    fireworks::confetti(p, r, t - 0.2, 15.0);
}
