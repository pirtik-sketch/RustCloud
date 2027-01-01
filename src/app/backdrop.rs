//! Rust, app/backdrop.rs, pencerenin arkasındaki bulanık kapak — çalan parça değişince yumuşakça geçer, müzikle hafifçe
//! nefes alır. Kapağın canlı rengi istenirse vurgu rengi olur. Önünde temanın manzarası (scene) yaşar.

use super::{App, Msg};
use crate::ambient;
use crate::scene::{self, Scene};
use crate::theme;
use crate::themes;
use eframe::egui::{self, Color32};
use std::time::{Duration, Instant};

const FADE: Duration = Duration::from_millis(900);

#[derive(Default)]
pub(super) struct Backdrop {
    /// istenen kapak (yükleniyor olabilir)
    want: Option<String>,
    cur: Option<egui::TextureHandle>,
    prev: Option<egui::TextureHandle>,
    since: Option<Instant>,
    accent: Option<Color32>,
    phase: f32,
    pulse: f32,
    last: Option<Instant>,
    /// manzara kaç saniyedir hareket ediyor
    scene_time: f64,
    scene_last: Option<Instant>,
}

impl Backdrop {
    pub fn visible(&self) -> bool {
        self.cur.is_some()
    }

    pub fn accent(&self) -> Option<Color32> {
        self.accent
    }

    fn fade(&self) -> f32 {
        let t = self
            .since
            .map_or(1.0, |s| s.elapsed().as_secs_f32() / FADE.as_secs_f32());
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Geçiş sürüyor mu (ekran sık çizilmeli)
    pub fn fading(&self) -> bool {
        self.fade() < 1.0
    }
}

impl App {
    /// Çalan parçanın kapağını iste (değiştiyse)
    pub(super) fn sync_backdrop(&mut self) {
        let on = (self.settings.ambient && self.settings.look != themes::CLASSIC)
            || self.settings.accent_art
            || self.now.open
            || self.pill.is_some();
        let want = if on {
            self.current().and_then(|t| t.art_url("t300x300"))
        } else {
            None
        };
        if want == self.backdrop.want {
            return;
        }
        self.backdrop.want = want.clone();
        let Some(url) = want else {
            // kapatıldı ya da çalan bir şey yok
            self.backdrop.cur = None;
            self.backdrop.prev = None;
            self.backdrop.accent = None;
            self.apply_theme();
            return;
        };
        let sc = self.sc.clone();
        self.spawn(move || {
            let img = sc.get_bytes(&url).ok().and_then(|b| {
                let img = image::load_from_memory(&b).ok()?.to_rgba8();
                let (w, h) = (img.width() as usize, img.height() as usize);
                let small = ambient::blur_cover(img.as_raw(), w, h);
                let n = ambient::SIZE;
                Some((
                    egui::ColorImage::from_rgba_unmultiplied([n, n], &small),
                    ambient::vivid(img.as_raw(), w, h),
                ))
            });
            Msg::Backdrop { url, img }
        });
    }

    pub(super) fn backdrop_ready(&mut self, url: String, img: Option<(egui::ColorImage, Option<Color32>)>) {
        if self.backdrop.want.as_deref() != Some(url.as_str()) {
            return; // bu arada başka parçaya geçildi
        }
        let Some((image, accent)) = img else { return };
        let tex = self.ctx.load_texture(
            format!("backdrop:{url}"),
            image,
            egui::TextureOptions {
                wrap_mode: egui::TextureWrapMode::MirroredRepeat,
                ..egui::TextureOptions::LINEAR
            },
        );
        let b = &mut self.backdrop;
        b.prev = b.cur.replace(tex);
        b.since = Some(Instant::now());
        b.accent = accent;
        self.apply_theme();
    }

    /// Panellerden önce, en alttaki katmana çizilir. `strong`: Şimdi Çalan ekranı (daha canlı)
    pub(super) fn paint_backdrop(&mut self, ctx: &egui::Context, strong: bool) {
        self.paint_sky(ctx, strong);
        self.paint_scene(ctx);
        self.party_sky(ctx);
    }

    fn paint_scene(&mut self, ctx: &egui::Context) {
        let Some(s) = self.scene() else { return };
        let now = Instant::now();
        let dt = self.backdrop.scene_last.replace(now).map_or(0.0, |l| {
            // pencere arkadayken durdu: dönünce taneler sıçramasın
            now.duration_since(l).as_secs_f64().min(0.1)
        });
        if self.scene_moves() {
            self.backdrop.scene_time += dt;
        }
        let (r, p) = (ctx.screen_rect(), theme::p());
        let own = Scene::of_look(&self.settings.look) == Some(s);
        let view = scene::View {
            rect: r,
            floor: r.bottom() - super::playerbar::bar_h(),
            // f32'nin duyarlığı günlerce açık kalınca yetmez: on saatte bir baştan
            time: (self.backdrop.scene_time % 36_000.0) as f32,
            dark: p.dark,
            blend: (!own).then_some(p.bg),
            under: true,
        };
        scene::paint(s, &ctx.layer_painter(egui::LayerId::background()), &view);
    }

    /// Arkada görünecek manzara
    pub(super) fn scene(&self) -> Option<Scene> {
        Scene::chosen(&self.settings.look, &self.settings.scene)
    }

    /// Manzara şu an hareket ediyor mu; pencere arkadayken ve arka plan hareketi kapalıyken donar
    pub(super) fn scene_moves(&self) -> bool {
        self.scene().is_some() && self.settings.ambient_motion && self.was_focused
    }

    fn paint_sky(&mut self, ctx: &egui::Context, strong: bool) {
        let p = theme::p();
        let r = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.rect_filled(r, 0.0, p.bg);
        if p.classic && !strong {
            return;
        }
        let cover = self.backdrop.visible() && (self.settings.ambient || strong);
        if !cover && !self.settings.glow {
            return;
        }
        let now = Instant::now();
        let moving = self.backdrop_moves() || (strong && self.settings.ambient_motion && self.is_playing());
        let beat = if moving {
            let n = self.viz_bands.len().clamp(1, 8);
            self.viz_bands.iter().take(n).sum::<f32>() / n as f32
        } else {
            0.0
        };
        let scene = self.scene().is_some();
        let b = &mut self.backdrop;
        let dt = b
            .last
            .map_or(0.0, |l| now.duration_since(l).as_secs_f32())
            .min(0.1);
        b.last = Some(now);
        if moving {
            b.phase += dt;
        }
        b.pulse += (beat - b.pulse) * (dt * 6.0).min(1.0);
        if !cover {
            let k = theme::glow_strength(p.dark) + b.pulse * 0.08;
            ambient::paint_glow(&painter, r, p.bg, &p.glow, b.phase, k);
            return;
        }
        // kapak temanın ışıklarının üstüne yarı saydam biner: renk kapaktan, hava temadan gelir
        let k = if strong {
            1.0
        } else {
            ambient::paint_glow(
                &painter,
                r,
                p.bg,
                &p.glow,
                b.phase,
                theme::glow_strength(p.dark) * 1.6,
            );
            // manzara varken kapak yalnızca hafif bir renk verir
            if scene {
                0.3
            } else {
                0.55
            }
        };
        let t = b.fade();
        if let Some(prev) = &b.prev {
            if t < 1.0 {
                let a = k * (1.0 - t) / (1.0 - k * t);
                ambient::paint(&painter, r, prev.id(), b.phase, b.pulse, a);
            }
        }
        if let Some(cur) = &b.cur {
            ambient::paint(&painter, r, cur.id(), b.phase, b.pulse, k * t);
        }
        if t >= 1.0 {
            b.prev = None;
        }
        // yazılar okunur kalsın diye üstüne zemin renginde perde
        let veil = |a: u8| theme::film(p.bg, a);
        let (top, bottom) = match (p.dark, strong) {
            (true, false) => (112, 196),
            (true, true) => (84, 158),
            (false, false) => (176, 226),
            (false, true) => (150, 200),
        };
        super::widgets::vgradient(&painter, r, veil(top), veil(bottom));
    }
}
