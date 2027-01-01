//! Rust, app/scenepage.rs, boşta sahnesi — bilgisayarın başından kalkınca bütün pencerede saat, kapak ve söylenen satır,
//! arkada yaşayan manzara. Uykuya dalarken karartılmış hâli açılır. Fareye ya da tuşa dokununca geri dönülür.

use super::lyricsview::LyrState;
use super::widgets::{self, one_line};
use super::{App, Sleep};
use crate::lyrics;
use crate::scene::{self, Scene};
use crate::stats::local_now;
use crate::theme;
use crate::util::civil;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, Event, Rect, Sense};
use std::time::{Duration, Instant};

/// Açıldıktan sonra bu süre içindeki kıpırtılar kapatmaz (açan tıklamanın artçısı)
const DEAF: f32 = 0.7;
/// Fare bu kadar yol alınca geri dönülür; masanın sallanması yetmesin
const SHAKE: f32 = 14.0;

pub(super) struct SceneOn {
    /// uyku için karartılmış
    dim: bool,
    since: Instant,
    /// kendiliğinden açıldı (ilk seferinde nereden kapatılacağı yazar)
    auto: bool,
    moved: f32,
    /// biz tam ekran yaptık
    full: bool,
}

#[derive(Default)]
pub(super) struct Idle {
    pub on: Option<SceneOn>,
    /// pencerede en son ne zaman bir şey yapıldı
    touched: Option<Instant>,
    time: f64,
    last: Option<Instant>,
}

impl App {
    /// Sahneyi aç; `dim`: uyku için karanlık
    pub(super) fn open_scene(&mut self, dim: bool) {
        self.start_scene(dim, false);
    }

    fn start_scene(&mut self, dim: bool, auto: bool) {
        if self.mini {
            self.set_mini(false);
        }
        self.close_karaoke();
        let full = !auto && !self.now.fullscreen;
        if full {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        self.idle.on = Some(SceneOn {
            dim,
            since: Instant::now(),
            auto,
            moved: 0.0,
            full,
        });
        self.palette = None;
        self.sound = None;
        self.queue_open = false;
    }

    /// Ayarlardaki seçenekler: ne zaman açılsın, arkasında ne olsun
    pub(super) fn scene_rows(&mut self, ui: &mut egui::Ui) {
        let mut done = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
            for m in [0u32, 3, 5, 10, 20] {
                let name = match m {
                    0 => t!("Kapalı", "Off").to_owned(),
                    m => tf!("{} dk sonra", "After {} min", m),
                };
                if widgets::chip(ui, &name, self.settings.idle_scene == m).clicked() {
                    self.settings.idle_scene = m;
                    done = true;
                }
            }
            if widgets::pill(ui, t!("Şimdi aç", "Open it now"), false).clicked() {
                self.open_scene(false);
            }
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
            let own = (t!("Arka plandaki", "Same as the background"), "");
            let all = Scene::ALL.into_iter().map(|s| (s.name(), s.key()));
            for (name, key) in std::iter::once(own).chain(all) {
                if widgets::chip(ui, name, self.settings.idle_look == key).clicked() {
                    self.settings.idle_look = key.to_owned();
                    done = true;
                }
            }
        });
        if done {
            self.save_settings();
        }
    }

    pub(super) fn close_scene(&mut self) {
        let Some(s) = self.idle.on.take() else { return };
        self.idle.touched = Some(Instant::now());
        if s.full {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.now.fullscreen));
        }
        if s.auto && self.settings.idle_seen < 3 {
            self.settings.idle_seen += 1;
            self.save_settings();
        }
    }

    /// Her karede: dokunuldu mu, yeterince uzun süredir boşta mı
    pub(super) fn tick_idle(&mut self, ctx: &egui::Context) {
        let (moved, touched) = ctx.input(|i| {
            let hit = i.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key { pressed: true, .. }
                        | Event::PointerButton { pressed: true, .. }
                        | Event::MouseWheel { .. }
                        | Event::Touch { .. }
                        | Event::Text(_)
                )
            });
            (i.pointer.delta().length(), hit)
        });
        let now = Instant::now();
        if moved > 0.0 || touched || self.idle.touched.is_none() {
            self.idle.touched = Some(now);
        }
        if let Some(s) = &mut self.idle.on {
            if s.since.elapsed().as_secs_f32() > DEAF {
                s.moved += moved;
                if touched || s.moved > SHAKE {
                    self.close_scene();
                }
            }
            return;
        }
        let mins = self.settings.idle_scene as u64;
        // sözlere, oyuna ya da karaokeye bakan boşta değildir
        let busy = self.now.open
            || self.mini
            || self.pill.is_some()
            || self.karaoke.is_some()
            || self.waker.ringing()
            || self.party_on()
            || self.page.view == super::View::Quiz
            || self.page.view == super::View::Visualizer;
        if mins == 0 || busy || !self.is_playing() {
            return;
        }
        let want = Duration::from_secs(mins * 60);
        let here = self.idle.touched.map_or(Duration::ZERO, |t| t.elapsed());
        // başka bir programda çalışılıyor olabilir: bütün bilgisayar boşta olmalı
        let away = crate::winext::idle_for().map_or(here, |d| d.min(here));
        if away >= want {
            self.start_scene(false, true);
        } else {
            ctx.request_repaint_after((want - away).min(Duration::from_secs(20)));
        }
    }

    pub(super) fn scene_view(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.idle.on else { return };
        let (dim, age, auto) = (s.dim, s.since.elapsed().as_secs_f32(), s.auto);
        let k = (age / 0.9).clamp(0.0, 1.0);
        let screen = ctx.screen_rect();
        ctx.set_cursor_icon(CursorIcon::None);
        self.ensure_lyrics();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                ui.allocate_rect(screen, Sense::hover());
                let q = ui.painter().clone();
                self.scene_back(&q, screen, dim);
                ui.multiply_opacity(k);
                // ekranda iz kalmasın diye her şey çok yavaş gezinir
                let t = self.idle.time as f32;
                let drift = vec2((t * 0.043).sin() * 22.0, (t * 0.031).cos() * 15.0);
                let area = screen.translate(drift).shrink2(vec2(60.0, 48.0));
                self.scene_clock(ui, area, dim);
                if let Some(t) = self.current().cloned() {
                    self.scene_track(ui, area, &t, dim);
                }
                if age < 6.0 {
                    let fade = ((6.0 - age) / 1.0).min(1.0);
                    let text = if auto && self.settings.idle_seen < 3 {
                        t!(
                            "Fareyi oynat, geri dön  ·  Ayarlar → Görünüm → Boşta sahnesi",
                            "Move the mouse to go back  ·  Settings → Appearance → Idle scene"
                        )
                    } else {
                        t!("Geri dönmek için fareyi oynat", "Move the mouse to go back")
                    };
                    q.text(
                        pos2(screen.center().x, screen.top() + 34.0),
                        Align2::CENTER_CENTER,
                        text,
                        theme::regular(13.0),
                        theme::film(Color32::WHITE, (150.0 * fade * k) as u8),
                    );
                }
            });
        let moving = self.settings.ambient_motion;
        ctx.request_repaint_after(Duration::from_millis(if moving { 33 } else { 250 }));
    }

    /// Gök: temanın manzarası (yoksa seçilen), karartılmışsa üstünde koyu perde
    fn scene_back(&mut self, q: &egui::Painter, r: Rect, dim: bool) {
        let now = Instant::now();
        let dt = self
            .idle
            .last
            .replace(now)
            .map_or(0.0, |l| now.duration_since(l).as_secs_f64().min(0.1));
        if self.settings.ambient_motion {
            self.idle.time += dt;
        }
        let pick = Scene::ALL
            .into_iter()
            .find(|s| s.key() == self.settings.idle_look);
        let show = pick.or(self.scene()).unwrap_or(Scene::Aurora);
        // manzaraların kendi gece göğü: tema açık renk olsa da burada karanlıktır
        let (top, low) = show.sky();
        widgets::vgradient(q, r, top, low);
        let view = scene::View {
            // dalgalanan perdelerin ucu görünmesin
            rect: r.expand2(vec2(90.0, 0.0)),
            floor: r.bottom(),
            time: (self.idle.time % 36_000.0) as f32,
            dark: true,
            blend: None,
            under: false,
        };
        scene::paint(show, q, &view);
        let veil = if dim { 200 } else { 36 };
        q.rect_filled(r, 0.0, Color32::from_black_alpha(veil));
        if !dim {
            // yazıların altı biraz daha koyu
            let low = r.with_min_y(r.bottom() - r.height() * 0.42);
            widgets::vgradient(q, low, Color32::TRANSPARENT, Color32::from_black_alpha(150));
        }
    }

    fn scene_clock(&self, ui: &egui::Ui, r: Rect, dim: bool) {
        let now = local_now() as i64;
        let clock = format!(
            "{:02}:{:02}",
            now.rem_euclid(86_400) / 3600,
            now.rem_euclid(3600) / 60
        );
        let (_, m, d) = civil(now.div_euclid(86_400));
        let day = now.div_euclid(86_400);
        let date = format!("{}, {}", super::card::date_text(m, d), super::story::weekday(day));
        // gece göz yormayan sıcak bir ton
        let (ink, soft) = match dim {
            true => (Color32::from_rgb(168, 118, 78), Color32::from_rgb(104, 76, 56)),
            false => (theme::film(Color32::WHITE, 245), theme::film(Color32::WHITE, 190)),
        };
        let size = (r.height() * 0.24).clamp(64.0, 210.0);
        let at = if dim {
            r.center() - vec2(0.0, size * 0.2)
        } else {
            pos2(r.center().x, r.top() + r.height() * 0.3)
        };
        let q = ui.painter();
        q.text(at, Align2::CENTER_CENTER, clock, theme::bold(size), ink);
        let below = at + vec2(0.0, size * 0.6);
        q.text(
            below,
            Align2::CENTER_TOP,
            date,
            theme::regular((size * 0.13).max(15.0)),
            soft,
        );
        let line = match self.sleep {
            Sleep::At(t) if dim => {
                let m = t.saturating_duration_since(Instant::now()).as_secs().div_ceil(60);
                tf!("müzik {} dk sonra susacak", "the music stops in {} min", m)
            }
            _ => return,
        };
        q.text(
            below + vec2(0.0, size * 0.13 + 22.0),
            Align2::CENTER_TOP,
            line,
            theme::regular(14.0),
            soft,
        );
    }

    fn scene_track(&mut self, ui: &mut egui::Ui, r: Rect, t: &crate::sc::Track, dim: bool) {
        let side = if dim {
            0.0
        } else {
            (r.height() * 0.15).clamp(64.0, 120.0)
        };
        let (ink, soft) = match dim {
            true => (Color32::from_rgb(120, 88, 64), Color32::from_rgb(84, 62, 48)),
            false => (Color32::WHITE, theme::film(Color32::WHITE, 185)),
        };
        if dim {
            // karanlıkta yalnızca ad, altta
            let text = format!("{} — {}", t.artist(), t.title());
            let g = one_line(ui, &text, theme::regular(14.0), ink, r.width() * 0.7);
            let at = pos2(r.center().x - g.size().x / 2.0, r.bottom() - g.size().y);
            ui.painter().galley(at, g, ink);
            return;
        }
        let art = Rect::from_min_size(pos2(r.left(), r.bottom() - side), vec2(side, side));
        widgets::shadow(ui.painter(), art, 12.0, 30.0, 120);
        let tex = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
        match tex {
            Some(x) => egui::Image::new((x, art.size())).rounding(12.0).paint_at(ui, art),
            None => widgets::art(ui, art, None, t.id, 12.0, false),
        }
        let x = art.right() + 20.0;
        let w = (r.width() * 0.5).min(r.right() - x);
        let mid = art.center().y;
        let g = one_line(
            ui,
            t.title(),
            theme::bold((side * 0.26).clamp(18.0, 30.0)),
            ink,
            w,
        );
        let h = g.size().y;
        ui.painter().galley(pos2(x, mid - h), g, ink);
        let g = one_line(
            ui,
            t.artist(),
            theme::regular((side * 0.19).clamp(14.0, 21.0)),
            soft,
            w,
        );
        ui.painter().galley(pos2(x, mid + 3.0), g, soft);
        // ince ilerleme çizgisi
        let f = (self.pos_ms() as f32 / t.duration_ms().max(1) as f32).clamp(0.0, 1.0);
        let bar = Rect::from_min_size(
            pos2(x, mid + 12.0 + (side * 0.19).clamp(14.0, 21.0) * 1.3),
            vec2(w.min(300.0), 3.0),
        );
        ui.painter()
            .rect_filled(bar, 1.5, theme::film(Color32::WHITE, 50));
        let done = Rect::from_min_size(bar.min, vec2(bar.width() * f, 3.0));
        ui.painter()
            .rect_filled(done, 1.5, theme::film(Color32::WHITE, 220));
        // söylenen satır
        let LyrState::Ready(s) = &self.lyr.state else {
            return;
        };
        let Some(l) = s.lyrics.as_ref().filter(|l| l.synced && !l.instrumental) else {
            return;
        };
        let ms = s.lyric_ms(self.pos_ms());
        let Some(x) = lyrics::current_line(&l.lines, ms).and_then(|i| l.lines.get(i)) else {
            return;
        };
        let k = ((ms - x.ms as i64) as f32 / 400.0).clamp(0.0, 1.0);
        let c = theme::film(Color32::WHITE, (235.0 * k) as u8);
        let size = (r.height() * 0.05).clamp(20.0, 44.0);
        let mut job = egui::text::LayoutJob::simple(x.text.clone(), theme::bold(size), c, r.width() * 0.8);
        job.halign = egui::Align::Center;
        let g = ui.fonts(|f| f.layout_job(job));
        let at = pos2(
            r.center().x,
            art.top() - g.size().y - size * 1.1 + (1.0 - k) * 8.0,
        );
        ui.painter().galley(at, g, c);
    }
}
