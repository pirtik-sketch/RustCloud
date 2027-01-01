//! Rust, app/airpanel.rs, ses panelinin "Ortam" sekmesi — müziğin altına yağmur, şömine, rüzgâr…; her biri kendi
//! düzeyiyle. Sesleri ambience.rs üretir, ses thread'i çalar.

use super::eqpanel::SoundTab;
use super::widgets;
use super::App;
use crate::ambience::Air;
use crate::icons::{self, Icon};
use crate::scene::Scene;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense};
use std::time::{Duration, Instant};

/// Simgesine basınca açılan sesin düzeyi
const START: f32 = 0.5;

pub(super) fn air_icon(a: Air) -> Icon {
    match a {
        Air::Rain => Icon::Drop,
        Air::Fire => Icon::Flame,
        Air::Wind => Icon::Wind,
        Air::Sea => Icon::Wave,
        Air::Night => Icon::Moon,
        Air::Vinyl => Icon::Dj,
    }
}

impl App {
    /// Her karede: düzeyler ve duyulup duyulmayacağı ses thread'ine
    pub(super) fn sync_air(&mut self) {
        // panel açıkken müzik çalmasa da duyulur ki sürgü oynatınca ne olduğu anlaşılsın
        let trying = self.sound == Some(SoundTab::Air);
        // müziğin durduğu bir an sonra görülür
        let hushed = self
            .air_hush
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1));
        if self.is_playing() && !hushed || trying {
            self.air_hush = None;
        }
        // uyku zamanlayıcısı müziği durdurdu, ortam sesi bir süre daha sürüyor
        if let Some((since, until)) = self.air_until {
            if Instant::now() >= until {
                self.air_until = None;
                self.air_hush = Some(Instant::now());
            } else if self.is_playing() && since.elapsed() > Duration::from_secs(1) {
                self.air_until = None; // müzik yeniden başlatıldı
            }
        }
        let late = self.air_until.is_some();
        let s = &self.settings;
        let air = self.player.air();
        for (a, v) in Air::ALL.into_iter().zip(&s.air) {
            air.set(a, *v);
        }
        air.set_mode(s.air_on && self.air_hush.is_none(), s.air_alone || trying || late);
    }

    fn air_level(&self, a: Air) -> f32 {
        self.settings.air.get(a as usize).copied().unwrap_or(0.0)
    }

    /// Şu an açık mı (sekmedeki ana düğme dahil)
    pub(super) fn air_plays(&self, a: Air) -> bool {
        self.settings.air_on && self.air_level(a) > 0.0
    }

    /// Açık olan ilk ses (alt çubuktaki simge için)
    pub(super) fn air_now(&self) -> Option<Air> {
        Air::ALL.into_iter().find(|a| self.air_plays(*a))
    }

    fn set_air(&mut self, a: Air, v: f32) {
        if let Some(x) = self.settings.air.get_mut(a as usize) {
            *x = v;
        }
        if v > 0.0 {
            self.settings.air_on = true;
        }
    }

    pub(super) fn toggle_air(&mut self, a: Air) {
        let v = if self.air_plays(a) { 0.0 } else { START };
        self.set_air(a, v);
        self.save_settings();
    }

    /// Arkadaki manzaraya yakışan ses
    fn scene_air(&self) -> Option<Air> {
        Some(match self.scene()? {
            Scene::Snow | Scene::Aurora | Scene::Space => Air::Wind,
            Scene::Rain => Air::Rain,
            Scene::Petals | Scene::Meadow => Air::Night,
            Scene::Sea => Air::Sea,
            Scene::Autumn => Air::Fire,
        })
    }

    pub(super) fn air_tab(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        ui.label(
            RichText::new(t!(
                "Müziğin altından sessizce gider. Simgeye bas ya da sürgüyü çek, istediklerini karıştır.",
                "Plays softly under your music. Press an icon or pull a slider, and mix as many as you like."
            ))
            .size(12.5)
            .color(p.secondary),
        );
        ui.add_space(12.0);
        const GAP: f32 = 10.0;
        let w = (ui.available_width() - GAP) / 2.0;
        let mut done = false;
        for pair in Air::ALL.chunks(2) {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
            for (i, a) in pair.iter().enumerate() {
                let r = Rect::from_min_size(row.min + vec2(i as f32 * (w + GAP), 0.0), vec2(w, 62.0));
                done |= self.air_card(ui, r, *a);
            }
            ui.add_space(GAP);
        }
        ui.add_space(4.0);
        widgets::hrow(ui, 28.0, |ui| {
            let mut on = self.settings.air_alone;
            if widgets::toggle(ui, &mut on).changed() {
                self.settings.air_alone = on;
                done = true;
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(t!("Müzik dururken de sürsün", "Keep going when the music stops"))
                    .size(13.0)
                    .color(p.text),
            );
            if let Some(a) = self.scene_air().filter(|a| !self.air_plays(*a)) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::chip(ui, t!("Manzaranın sesi", "Match the scenery"), false).clicked() {
                        self.set_air(a, START);
                        done = true;
                    }
                });
            }
        });
        if done {
            self.save_settings();
        }
    }

    /// Bir ses: simge, ad, sürgü. Değişiklik bittiyse true (kaydetmek için)
    fn air_card(&mut self, ui: &mut egui::Ui, r: Rect, a: Air) -> bool {
        let p = theme::p();
        let on = self.air_plays(a);
        ui.painter().rect_filled(r, theme::r(4.0, 12.0), p.card);
        let ir = Rect::from_center_size(pos2(r.left() + 27.0, r.center().y), vec2(36.0, 36.0));
        let ib = ui
            .interact(ir, ui.id().with(("air", a as usize)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let (fill, ink) = if on {
            (p.accent, p.on_accent)
        } else if ib.hovered() {
            (p.surface, p.text)
        } else {
            (p.surface, p.secondary)
        };
        ui.painter().circle_filled(ir.center(), 18.0, fill);
        icons::paint(ui.painter(), air_icon(a), ir.shrink(9.5), ink);
        let mut done = false;
        if ib.clicked() {
            self.toggle_air(a);
        }
        let x = r.left() + 56.0;
        ui.painter().text(
            pos2(x, r.top() + 12.0),
            Align2::LEFT_TOP,
            a.name(),
            theme::bold(13.0),
            if on { p.text } else { p.secondary },
        );
        let sr = Rect::from_min_max(
            pos2(x, r.bottom() - 28.0),
            pos2(r.right() - 12.0, r.bottom() - 8.0),
        );
        let mut v = if self.settings.air_on {
            self.air_level(a)
        } else {
            0.0
        };
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("air_slider", a as usize))
                .max_rect(sr),
        );
        child.spacing_mut().slider_width = sr.width();
        let filled = v > 0.0;
        let s = child.add(
            egui::Slider::new(&mut v, 0.0..=1.0)
                .show_value(false)
                .trailing_fill(filled),
        );
        if s.changed() {
            // en alttaki küçük aralık "kapalı"dır
            self.set_air(a, if v < 0.03 { 0.0 } else { v });
        }
        done |= s.drag_stopped() || s.changed() && !s.dragged();
        done
    }
}
