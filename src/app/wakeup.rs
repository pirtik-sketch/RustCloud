//! Rust, app/wakeup.rs, "Müzikle uyan" — çalar saatin kurulduğu pencere ve çaldığında açılan gün doğumu ekranı.
//! Takvim alarm.rs'te; pencere gizliyken ya da ekran kilitliyken saati devam ettirici (continuer.rs) çalar.

use super::origin::Origin;
use super::widgets;
use super::{App, Sleep};
use crate::alarm::{self, Due, Wake};
use crate::continuer::WakeJob;
use crate::icons::{self, Icon};
use crate::sc::Track;
use crate::stats;
use crate::theme;
use crate::util;
use crate::winext::WakeTimer;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Order, Rect, RichText, Sense};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Uyandırma listesinde en çok bu kadar parça
const LIST: usize = 60;
/// Liste bu aralıkla yenilenir (yeni beğeniler girsin, sıra değişsin)
const REFRESH: Duration = Duration::from_secs(20 * 60);
/// Müzik bu sürede başlamazsa çanlar çalar
const PATIENCE: Duration = Duration::from_secs(20);
/// Uykudaki bilgisayar bu kadar önce uyandırılır (ağ bağlansın)
const WAKE_EARLY: i64 = 45;
/// Denemede ses bu kadar saniyede yükselir
const TEST_RAMP: f32 = 12.0;

struct Ring {
    since: Instant,
    ramp: f32,
    target: f32,
    /// çalmaya başlamadan önceki ses düğmesi
    before: f32,
    heard: bool,
    bells: bool,
    sent: f32,
}

#[derive(Default)]
pub(super) struct Waker {
    pub open: bool,
    ring: Option<Ring>,
    list: Arc<Vec<Track>>,
    listed: Option<Instant>,
    /// kurulu zamanlayıcı ve hangi çalış için
    timer: Option<(i64, Option<WakeTimer>)>,
}

impl Waker {
    pub fn ringing(&self) -> bool {
        self.ring.is_some()
    }
}

enum Do {
    Stop,
    Snooze,
    Keep,
}

fn now() -> i64 {
    stats::local_now() as i64
}

pub(super) fn day_name(k: i64) -> &'static str {
    [
        t!("Pzt", "Mon"),
        t!("Sal", "Tue"),
        t!("Çar", "Wed"),
        t!("Per", "Thu"),
        t!("Cum", "Fri"),
        t!("Cmt", "Sat"),
        t!("Paz", "Sun"),
    ][k.rem_euclid(7) as usize]
}

/// "yarın 07:30", "Cum 07:30"
fn when_text(next: i64) -> String {
    let (day, today) = (next.div_euclid(86_400), now().div_euclid(86_400));
    let clock = format!(
        "{:02}:{:02}",
        next.rem_euclid(86_400) / 3600,
        next.rem_euclid(3600) / 60
    );
    match day - today {
        0 => tf!("bugün {}", "today {}", clock),
        1 => tf!("yarın {}", "tomorrow {}", clock),
        _ => format!("{} {}", day_name(day + 3), clock),
    }
}

impl App {
    /// Kuruluysa ne zaman çalacağı
    pub(super) fn alarm_label(&self) -> Option<String> {
        let a = &self.settings.alarm;
        a.on.then(|| when_text(a.next))
    }

    fn alarm_changed(&mut self) {
        self.settings.alarm.plan(now());
        self.waker.listed = None;
        self.save_settings();
    }

    /// Seçilen kaynaktan karışık bir liste; boşsa beğeniler, geçmiş, dosyalar
    fn wake_list(&mut self) -> Vec<Track> {
        let files = |s: &Self| s.files.shelf.tracks();
        let first = match self.settings.alarm.source {
            Wake::Likes => self.likes.clone(),
            Wake::List(id) => self
                .locals
                .iter()
                .find(|l| l.id == id)
                .map(|l| l.tracks.clone())
                .unwrap_or_default(),
            Wake::Files => files(self),
            Wake::Queue => {
                let c = self.cur.unwrap_or(0);
                let q: Vec<Track> = self.queue.iter().skip(c).cloned().collect();
                if self.queue_ready(&q) {
                    return self.ready_tracks(q);
                }
                Vec::new()
            }
        };
        let mut list = self.ready_tracks(first);
        for other in [self.likes.clone(), self.history.clone(), files(self)] {
            if list.is_empty() {
                list = self.ready_tracks(other);
            }
        }
        util::shuffle(&mut list, &mut self.rng);
        // internet gitmiş olabilir: indirilmiş bir parça ikinci sırada dursun
        let near = |s: &Self, t: &Track| t.is_file() || s.offline_ids.contains(&t.id);
        if let Some(k) = list.iter().skip(1).position(|t| near(self, t)) {
            list.swap(1, k + 1);
        }
        list.truncate(LIST);
        list
    }

    fn queue_ready(&self, q: &[Track]) -> bool {
        q.iter().any(|t| self.can_play(t))
    }

    fn ready_tracks(&self, mut v: Vec<Track>) -> Vec<Track> {
        self.swap_in(&mut v);
        v.retain(|t| t.is_playable() && !t.is_preview());
        v
    }

    /// Devam ettiricinin bilmesi gereken: arayüz uyanmazsa o çalar
    pub(super) fn wake_job(&self) -> Option<WakeJob> {
        let a = &self.settings.alarm;
        (a.on && self.waker.ring.is_none()).then(|| WakeJob {
            at: a.next,
            tracks: self.waker.list.clone(),
            volume: a.volume,
            ramp: a.ramp as f32 * 60.0,
        })
    }

    pub(super) fn tick_alarm(&mut self) {
        let a = &self.settings.alarm;
        if a.on && self.waker.ring.is_none() {
            let next = a.next;
            if self.waker.listed.map_or(true, |t| t.elapsed() > REFRESH) {
                self.waker.listed = Some(Instant::now());
                self.waker.list = Arc::new(self.wake_list());
            }
            match alarm::due(next, now()) {
                Due::No => {}
                Due::Ring => self.ring(false),
                Due::Missed => {
                    self.settings.alarm.done(now());
                    self.save_settings();
                }
            }
        }
        let a = &self.settings.alarm;
        let want = if a.on { a.next } else { 0 };
        if self.waker.timer.as_ref().map_or(0, |t| t.0) != want {
            // yerel saatten evrensel saate
            let unix = want - stats::local_offset() - WAKE_EARLY;
            self.waker.timer = (want != 0).then(|| (want, WakeTimer::at(unix)));
        }
        self.tick_ring();
    }

    /// Çal. `test`: ayarlardaki "Dene"
    pub(super) fn ring(&mut self, test: bool) {
        let a = self.settings.alarm.clone();
        if !test {
            self.settings.alarm.done(now());
            self.save_settings();
        }
        self.sleep = Sleep::Off;
        self.waker.open = false;
        self.set_pill(false);
        self.set_mini(false);
        self.close_karaoke();
        self.close_now();
        self.desktop.show_window();
        self.player.set_bells(false);
        let ramp = if test { TEST_RAMP } else { a.ramp as f32 * 60.0 };
        self.waker.ring = Some(Ring {
            since: Instant::now(),
            ramp,
            target: a.volume,
            before: self.volume,
            heard: false,
            bells: false,
            sent: 0.0,
        });
        self.tick_ring();
        let list = if test || self.waker.list.is_empty() {
            self.wake_list()
        } else {
            self.waker.list.to_vec()
        };
        if list.is_empty() || self.jam_locked() {
            self.wake_bells(true);
            return;
        }
        let from = Origin::named(t!("Müzikle uyan", "Wake up to music"));
        self.swap_queue(list, Some(from));
        self.start(0);
    }

    /// Pencere uyurken devam ettirici başlatmış: ekranı aç, müziğe dokunma
    pub(super) fn adopt_ring(&mut self, since: Instant) {
        let a = self.settings.alarm.clone();
        self.settings.alarm.done(now());
        self.save_settings();
        self.sleep = Sleep::Off;
        self.set_pill(false);
        self.set_mini(false);
        self.waker.ring = Some(Ring {
            since,
            ramp: a.ramp as f32 * 60.0,
            target: a.volume,
            before: self.volume,
            heard: false,
            bells: false,
            sent: 0.0,
        });
    }

    fn wake_bells(&mut self, on: bool) {
        self.player.set_bells(on);
        if let Some(r) = &mut self.waker.ring {
            r.bells = on;
        }
    }

    fn tick_ring(&mut self) {
        let playing = self.is_playing();
        let volume = self.volume;
        let Some(r) = &mut self.waker.ring else { return };
        r.heard |= playing;
        // ses düğmesine dokunulduysa artık o geçerli
        if (volume - r.before).abs() < 0.001 {
            let v = r.target * alarm::ramp(r.since.elapsed().as_secs_f32(), r.ramp);
            if (v - r.sent).abs() > 0.004 {
                r.sent = v;
                self.player.set_volume(v * v);
            }
        }
        let (heard, bells, late) = (r.heard, r.bells, r.since.elapsed() > PATIENCE);
        if heard && bells {
            self.wake_bells(false);
        } else if !heard && !bells && late {
            self.wake_bells(true);
        }
    }

    fn end_ring(&mut self, how: Do) {
        let Some(r) = self.waker.ring.take() else { return };
        self.player.set_bells(false);
        let touched = (self.volume - r.before).abs() > 0.001;
        match how {
            Do::Keep => {
                // yükselen ses olduğu yerde kalır
                let v = if touched { self.volume } else { r.sent };
                self.set_volume(v);
                return;
            }
            Do::Snooze => {
                let a = &mut self.settings.alarm;
                a.on = true;
                a.next = now() + alarm::SNOOZE;
                self.save_settings();
                self.notify(
                    tf!(
                        "{} dakika sonra yine çalarım",
                        "I'll ring again in {} minutes",
                        alarm::SNOOZE / 60
                    ),
                    false,
                );
            }
            Do::Stop => {}
        }
        // indirme sürüyorsa durdurduktan sonra başlamasın
        self.gen += 1;
        self.loading = false;
        self.player.stop();
        self.set_volume(if touched { self.volume } else { r.before });
    }

    // ---------------------------------------------------------------- çalınca

    pub(super) fn wake_view(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.waker.ring else { return };
        let t = r.since.elapsed().as_secs_f32();
        let light = (t / r.ramp.max(8.0)).clamp(0.0, 1.0);
        let bells = r.bells;
        let screen = ctx.screen_rect();
        let mut run = None;
        egui::Area::new(Id::new("wake"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                // alttaki düğmelere basılmasın
                ui.allocate_rect(screen, Sense::click_and_drag());
                sunrise(ui.painter(), screen, light, (t / 0.8).min(1.0));
                run = self.wake_card(ui, screen, bells);
            });
        if let Some(how) = run {
            self.end_ring(how);
        }
    }

    fn wake_card(&mut self, ui: &mut egui::Ui, r: Rect, bells: bool) -> Option<Do> {
        let c = r.center();
        let n = now();
        let hour = n.rem_euclid(86_400) / 3600;
        let clock = format!("{:02}:{:02}", hour, n.rem_euclid(3600) / 60);
        let hello = match hour {
            4..=11 => t!("Günaydın", "Good morning"),
            12..=17 => t!("Uyanma vakti", "Time to wake up"),
            _ => t!("Vakit geldi", "It's time"),
        };
        let pt = ui.painter();
        let big = (r.height() * 0.2).clamp(70.0, 150.0).round();
        let y = c.y - r.height() * 0.16;
        pt.text(
            pos2(c.x, y - big * 0.62),
            Align2::CENTER_CENTER,
            hello,
            theme::bold(26.0),
            theme::film(Color32::WHITE, 220),
        );
        pt.text(
            pos2(c.x, y + 14.0),
            Align2::CENTER_CENTER,
            clock,
            theme::bold(big),
            Color32::WHITE,
        );
        // çalan parça
        let line = match self.current() {
            Some(t) if !bells => format!("{} — {}", t.artist(), t.title()),
            _ => t!(
                "Müzik açılamadı, çanlar çalıyor",
                "Couldn't play music, so here are bells"
            )
            .to_owned(),
        };
        let line = if self.loading && !bells {
            t!("Müzik açılıyor…", "Starting the music…").to_owned()
        } else {
            line
        };
        let g = widgets::one_line(ui, &line, theme::regular(16.0), Color32::WHITE, r.width() * 0.7);
        ui.painter().galley(
            pos2(c.x - g.size().x / 2.0, y + big * 0.62 + 12.0),
            g,
            Color32::WHITE,
        );
        let mut run = None;
        let (w, h, gap) = (190.0, 52.0, 14.0);
        let top = (c.y + r.height() * 0.22).min(r.bottom() - h - 30.0);
        for (i, (name, how, strong)) in [
            (
                tf!("{} dk ertele", "Snooze {} min", alarm::SNOOZE / 60),
                Do::Snooze,
                false,
            ),
            (t!("Müzik sürsün", "Keep the music").to_owned(), Do::Keep, true),
            (t!("Durdur", "Stop").to_owned(), Do::Stop, false),
        ]
        .into_iter()
        .enumerate()
        {
            let b = Rect::from_min_size(
                pos2(c.x - (3.0 * w + 2.0 * gap) / 2.0 + i as f32 * (w + gap), top),
                vec2(w, h),
            );
            let resp = ui
                .interact(b, ui.id().with(("wake_b", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let (fill, ink) = if strong {
                let k = if resp.hovered() { 255 } else { 235 };
                (theme::film(Color32::WHITE, k), Color32::from_rgb(70, 34, 60))
            } else {
                let k = if resp.hovered() { 150 } else { 105 };
                (theme::film(Color32::from_rgb(44, 20, 56), k), Color32::WHITE)
            };
            ui.painter().rect_filled(b, h / 2.0, fill);
            ui.painter()
                .text(b.center(), Align2::CENTER_CENTER, name, theme::bold(15.5), ink);
            if resp.clicked() {
                run = Some(how);
            }
        }
        run
    }

    // ---------------------------------------------------------------- kurma penceresi

    pub(super) fn alarm_window(&mut self, ctx: &egui::Context) {
        if !self.waker.open {
            return;
        }
        let p = theme::p();
        let mut open = true;
        let mut test = false;
        let was = self.settings.alarm.clone();
        egui::Window::new(t!("Müzikle uyan", "Wake up to music"))
            .id(Id::new("alarm"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.add_space(4.0);
                self.alarm_clock(ui);
                ui.add_space(14.0);
                let a = &mut self.settings.alarm;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for k in 0..7 {
                        let on = a.days >> k & 1 == 1;
                        if widgets::chip(ui, day_name(k), on).clicked() {
                            a.days ^= 1 << k;
                            a.on = true;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(if a.days == 0 {
                        t!(
                            "Gün seçmezsen yalnızca bir kez çalar.",
                            "Rings only once if you don't pick a day."
                        )
                    } else {
                        t!("Seçtiğin günlerde çalar.", "Rings on the days you picked.")
                    })
                    .size(12.5)
                    .color(p.secondary),
                );
                ui.add_space(14.0);
                self.alarm_source(ui);
                ui.add_space(8.0);
                let a = &mut self.settings.alarm;
                line(ui, t!("Ses yükselsin", "Fade in over"), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for m in [10u32, 5, 2, 0] {
                        let name = match m {
                            0 => t!("Hemen", "At once").to_owned(),
                            m => tf!("{} dk", "{} min", m),
                        };
                        if widgets::chip(ui, &name, a.ramp == m).clicked() {
                            a.ramp = m;
                        }
                    }
                });
                line(ui, t!("Ulaşacağı ses", "Up to volume"), |ui| {
                    ui.label(RichText::new(tf!("%{:.0}", "{:.0}%", a.volume * 100.0)).size(13.0));
                    ui.spacing_mut().slider_width = 170.0;
                    ui.add(
                        egui::Slider::new(&mut a.volume, 0.1..=1.0)
                            .show_value(false)
                            .trailing_fill(true),
                    );
                });
                ui.add_space(12.0);
                ui.label(
                    RichText::new(if cfg!(windows) {
                        t!(
                            "Bilgisayar ve RustCloud açık kalmalı (tepside olabilir). Uykudaysa uyandırmayı denerim; Windows'un güç ayarı izin vermiyorsa çalamam.",
                            "The computer and RustCloud must stay on (the tray is fine). I'll try to wake it from sleep, but Windows power settings may not allow it."
                        )
                    } else {
                        t!(
                            "Bilgisayar ve RustCloud açık kalmalı.",
                            "The computer and RustCloud must stay on."
                        )
                    })
                    .size(12.0)
                    .color(p.faint),
                );
                ui.add_space(12.0);
                widgets::hrow(ui, 32.0, |ui| {
                    let text = match self.settings.alarm.on {
                        true => {
                            let next = self.settings.alarm.next;
                            tf!(
                                "{}, {} sonra",
                                "{}, in {}",
                                when_text(next),
                                alarm::left_text(next - now())
                            )
                        }
                        false => t!("Kapalı", "Off").to_owned(),
                    };
                    ui.label(RichText::new(text).font(theme::bold(13.5)).color(p.accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        test = widgets::pill(ui, t!("Dene", "Try it"), false)
                            .on_hover_text(t!(
                                "Şimdi çalar, ses birkaç saniyede yükselir",
                                "Rings now, with a quick fade in"
                            ))
                            .clicked();
                    });
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        if self.settings.alarm != was {
            self.alarm_changed();
        }
        self.waker.open = open;
        if test {
            self.ring(true);
        }
    }

    /// Büyük saat, oklar ve ana düğme
    fn alarm_clock(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let a = &mut self.settings.alarm;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 108.0), Sense::hover());
        ui.painter().rect_filled(r, theme::r(4.0, 16.0), p.card);
        let ink = if a.on { p.text } else { p.faint };
        let mid = pos2(r.left() + 150.0, r.center().y);
        ui.painter()
            .text(mid, Align2::CENTER_CENTER, ":", theme::bold(54.0), ink);
        for (k, dx, value, step, small) in [(0, -52.0, a.at / 60, 60i32, 60i32), (1, 52.0, a.at % 60, 5, 1)] {
            let c = mid + vec2(dx, 0.0);
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                format!("{value:02}"),
                theme::bold(54.0),
                ink,
            );
            let mut add = 0;
            for (up, dy) in [(true, -42.0), (false, 42.0)] {
                let b = Rect::from_center_size(c + vec2(0.0, dy), vec2(60.0, 20.0));
                let resp = ui
                    .interact(b, ui.id().with(("alarm_step", k, up)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let col = if resp.hovered() { p.accent } else { p.secondary };
                arrow(ui.painter(), b.center(), up, col);
                if resp.clicked() {
                    add += if up { step } else { -step };
                }
            }
            // rakamın üstünde teker: dakikada birer birer
            let zone = Rect::from_center_size(c, vec2(78.0, 100.0));
            if ui.rect_contains_pointer(zone) {
                let y = ui.input(|i| i.raw_scroll_delta.y);
                if y != 0.0 {
                    add += if y > 0.0 { small } else { -small };
                }
            }
            if add != 0 {
                // saat ve dakika kendi içinde döner
                let (h, m) = (a.at as i32 / 60, a.at as i32 % 60);
                let (h, m) = if k == 0 {
                    ((h + add / 60).rem_euclid(24), m)
                } else {
                    (h, (m + add).rem_euclid(60))
                };
                a.at = (h * 60 + m) as u32;
                a.on = true;
            }
        }
        let b = Rect::from_center_size(pos2(r.right() - 60.0, r.center().y), vec2(48.0, 28.0));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("alarm_on").max_rect(b));
        widgets::toggle(&mut child, &mut a.on);
        icons::paint(
            ui.painter(),
            Icon::Clock,
            Rect::from_center_size(pos2(r.left() + 40.0, r.center().y), vec2(26.0, 26.0)),
            if a.on { p.accent } else { p.faint },
        );
    }

    fn alarm_source(&mut self, ui: &mut egui::Ui) {
        let names = self.local_names();
        let has_files = !self.files.shelf.items.is_empty();
        let a = &mut self.settings.alarm;
        let name = |s: Wake| match s {
            Wake::Likes => t!("Beğenilerim", "My likes").to_owned(),
            Wake::Queue => t!("Kaldığım sıra", "Where I left off").to_owned(),
            Wake::Files => t!("Dosyalarım", "My files").to_owned(),
            Wake::List(id) => names.iter().find(|n| n.0 == id).map_or_else(
                || t!("(silinmiş liste)", "(deleted playlist)").to_owned(),
                |n| n.1.clone(),
            ),
        };
        line(ui, t!("Ne çalsın", "Play"), |ui| {
            egui::ComboBox::from_id_salt("alarm_source")
                .selected_text(name(a.source))
                .width(200.0)
                .show_ui(ui, |ui| {
                    let mut all = vec![Wake::Likes, Wake::Queue];
                    if has_files {
                        all.push(Wake::Files);
                    }
                    all.extend(names.iter().map(|n| Wake::List(n.0)));
                    for s in all {
                        ui.selectable_value(&mut a.source, s, name(s));
                    }
                });
        });
    }
}

/// Solda ad, sağda kontrol
fn line(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    widgets::hrow(ui, 36.0, |ui| {
        ui.label(RichText::new(name).size(13.5).color(theme::p().text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

fn arrow(p: &egui::Painter, c: egui::Pos2, up: bool, color: Color32) {
    let s = if up { -1.0 } else { 1.0 };
    p.add(egui::Shape::line(
        vec![
            c + vec2(-8.0, -4.0 * s),
            c + vec2(0.0, 4.0 * s),
            c + vec2(8.0, -4.0 * s),
        ],
        egui::Stroke::new(2.2_f32, color),
    ));
}

/// Gece mavisinden gün doğumuna: `light` 0..1, `k` ekranın belirişi
fn sunrise(p: &egui::Painter, r: Rect, light: f32, k: f32) {
    let c = Color32::from_rgb;
    let night = [c(8, 12, 34), c(26, 22, 62), c(58, 32, 78)];
    let dawn = [c(38, 62, 132), c(206, 104, 128), c(255, 176, 104)];
    let col: Vec<Color32> = (0..3)
        .map(|i| theme::mix(night[i], dawn[i], light))
        .map(|c| theme::film(c, (k * 255.0) as u8))
        .collect();
    let mid = r.top() + r.height() * 0.62;
    let (a, b) = (
        Rect::from_min_max(r.min, pos2(r.right(), mid)),
        Rect::from_min_max(pos2(r.left(), mid), r.max),
    );
    widgets::vgradient(p, a, col[0], col[1]);
    widgets::vgradient(p, b, col[1], col[2]);
    // ufkun altından yükselen güneş
    let sun = pos2(
        r.center().x,
        r.bottom() + 90.0 - (90.0 + r.height() * 0.10) * light,
    );
    let mut m = egui::Mesh::default();
    let glow = theme::film(c(255, 214, 150), (k * (60.0 + 110.0 * light)) as u8);
    let rad = r.height() * (0.45 + 0.35 * light);
    m.colored_vertex(sun, glow);
    const N: u32 = 48;
    for i in 0..N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        m.colored_vertex(sun + vec2(a.cos(), a.sin()) * rad, Color32::TRANSPARENT);
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N);
    }
    p.add(egui::Shape::mesh(m));
}
