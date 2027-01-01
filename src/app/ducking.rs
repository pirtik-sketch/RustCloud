//! Rust, app/ducking.rs, "biri konuşunca müziği kıs" ayarı ve dinleyicinin açılıp kapanması (bkz. duck.rs)

use super::widgets;
use super::App;
use crate::duck::{Config, Ducker, SUPPORTED};
use crate::theme;
use eframe::egui::{self, vec2, RichText};

impl App {
    /// Her karede: dinleyici ayara uysun
    pub(super) fn sync_duck(&mut self) {
        let s = &self.settings;
        let want = (SUPPORTED && s.duck).then_some(Config {
            all: s.duck_all,
            // birlikte dinlerken duraklatmak odadaki herkesi durdururdu
            pause: s.duck_pause && !self.jam.active(),
            to: s.duck_to,
        });
        if want == self.ducker.as_ref().map(|d| d.config) {
            return;
        }
        self.ducker = None;
        if let Some(c) = want {
            let ctx = self.ctx.clone();
            self.ducker = Some(Ducker::start(self.player.clone(), c, move || {
                ctx.request_repaint()
            }));
        }
    }

    /// Müziği o an kısan uygulama
    pub(super) fn ducked_by(&self) -> Option<String> {
        self.ducker.as_ref()?.talking()
    }

    pub(super) fn duck_row(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let mut on = self.settings.duck;
        ui.horizontal(|ui| {
            if widgets::toggle(ui, &mut on).changed() {
                self.settings.duck = on;
                self.save_settings();
            }
            if let Some(by) = self.ducked_by() {
                let text = match by.as_str() {
                    "" => t!("Şu an kısık", "Turned down now").to_owned(),
                    by => tf!("{} konuşuyor", "{} is talking", by),
                };
                ui.label(RichText::new(text).size(13.0).color(p.accent));
            }
        });
        if !on {
            return;
        }
        ui.add_space(8.0);
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let s = &mut self.settings;
            for (all, name) in [
                (false, t!("Sohbet uygulamaları", "Chat apps")),
                (true, t!("Bütün uygulamalar", "Every app")),
            ] {
                if widgets::chip(ui, name, s.duck_all == all).clicked() {
                    s.duck_all = all;
                    changed = true;
                }
            }
            ui.add_space(14.0);
            for (pause, name) in [(false, t!("Kıs", "Turn down")), (true, t!("Duraklat", "Pause"))] {
                if widgets::chip(ui, name, s.duck_pause == pause).clicked() {
                    s.duck_pause = pause;
                    changed = true;
                }
            }
        });
        if !self.settings.duck_pause {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let text = t!("Kısılınca kalan ses", "Volume while turned down");
                ui.label(RichText::new(text).size(13.0).color(p.secondary));
                let mut v = (self.settings.duck_to * 100.0).round();
                let fmt = |v: f64, _| tf!("%{:.0}", "{:.0}%", v);
                let slider = egui::Slider::new(&mut v, 0.0..=80.0).step_by(5.0);
                let r = ui.add(slider.custom_formatter(fmt));
                if r.drag_stopped() || r.changed() && !r.dragged() {
                    self.settings.duck_to = v / 100.0;
                    changed = true;
                } else if r.dragged() {
                    // sürüklerken dinleyici yeniden kurulmasın; bırakınca geçer
                    self.settings.duck_to = v / 100.0;
                }
            });
        }
        if changed {
            self.save_settings();
        }
    }
}
