//! Rust, app/ownsound.rs, "bu şarkı hep böyle çalsın" — parçanın kendi sesi (sounds.rs) varken ses paneli onu gösterir ve
//! değiştirir; kullanıcının her zamanki sesi kenarda bekler, sıradaki parçayla geri gelir

use super::widgets::{self, one_line};
use super::App;
use crate::eq::EqConfig;
use crate::icons::{self, Icon};
use crate::sc::Track;
use crate::sounds::{self, Sound};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Align2, Layout, Rect, RichText, Sense};

#[derive(Default)]
pub(super) struct OwnSound {
    /// ayarları hangi parçaya göre kurduk
    seen: Option<u64>,
    /// kendi sesiyle çalan parça ve kenarda bekleyen her zamanki ses
    usual: Option<(u64, Sound)>,
    /// çalan parça başladığında geçerli olan ses: özel ses kurulursa diğer şarkılar buna döner
    before: Option<Sound>,
    /// ayarlardaki liste penceresi
    pub list_open: bool,
}

impl App {
    /// Parça değiştiyse ses panelini onun sesine göre kur
    pub(super) fn sync_own_sound(&mut self) {
        // odadakiler şarkıyı olağan hızında dinler: birlikteyken özel sesler beklemede
        sounds::set_off(self.jam.active());
        let id = self.current_id();
        if id == self.own.seen {
            return;
        }
        self.own.seen = id;
        let usual = self.own.usual.take().map(|u| u.1);
        match id.and_then(|id| Some((id, sounds::of(id)?))) {
            Some((id, own)) => {
                let usual = usual.unwrap_or_else(|| Sound::of(&self.settings));
                own.put(&mut self.settings);
                self.own.usual = Some((id, usual));
            }
            None => {
                if let Some(u) = usual {
                    u.put(&mut self.settings);
                }
            }
        }
        self.own.before = Some(self.usual_sound());
    }

    /// Kendi sesiyle çalan parça
    fn own_track(&self) -> Option<&Track> {
        let id = self.own.usual.as_ref()?.0;
        self.current().filter(|t| t.id == id)
    }

    pub(super) fn has_own_sound(&self) -> bool {
        self.own_track().is_some()
    }

    /// Özel sesi olmayan parçaların sesi
    pub(super) fn usual_sound(&self) -> Sound {
        self.own
            .usual
            .as_ref()
            .map_or_else(|| Sound::of(&self.settings), |u| u.1)
    }

    /// Çıkış değişince gelen ekolayzer: çalan parçanın kendi sesi varsa ona dokunmaz
    pub(super) fn set_usual_eq(&mut self, eq: EqConfig) {
        match &mut self.own.usual {
            Some((_, u)) => u.eq = eq,
            None => self.settings.eq = eq,
        }
        self.eq.set(eq);
    }

    /// Paneldeki ayarlar değişti: çalan parçanın kendi sesi varsa ona yaz. false → herkesin sesi değişecek
    pub(super) fn tune_own(&self) -> bool {
        let Some(t) = self.own_track() else { return false };
        sounds::set(t, Sound::of(&self.settings));
        if let (Some(k), Some(l)) = (&self.karaoke, sounds::live(t.id)) {
            l.fx.set_vocal(k.cut); // karaokede vokal kısma ayardan bağımsız
        }
        true
    }

    /// Özel sesi olmayan parçaların kullandığı efektler
    pub(super) fn push_sound(&self, s: &Sound) {
        self.player.set_speed(s.speed, s.keep_pitch);
        self.player.set_reverb(s.reverb, s.room);
        self.player.set_pan8d(if s.pan8d { s.pan8d_rate } else { 0.0 });
        self.player.set_pitch(s.pitch);
        self.player.set_vocal_cut(s.vocal_cut);
        self.eq.set(s.eq);
    }

    pub(super) fn set_own_sound(&mut self, on: bool) {
        let Some(t) = self.current().filter(|_| !self.jam.active()).cloned() else {
            return;
        };
        if on {
            let now = Sound::of(&self.settings);
            let usual = self.own.before.unwrap_or(now);
            sounds::set(&t, now);
            self.own.usual = Some((t.id, usual));
            self.push_sound(&usual);
        } else {
            sounds::forget(t.id);
            if let Some((_, u)) = self.own.usual.take() {
                u.put(&mut self.settings);
            }
        }
        self.player.set_own(t.id, sounds::live(t.id));
        self.plan_reset = true; // hazırlanan sıradaki, eski çıkışa eklenmiş olabilir
        self.save_settings();
    }

    /// Ses panelinin altındaki anahtar
    pub(super) fn own_row(&mut self, ui: &mut egui::Ui) {
        let Some(t) = self.current().filter(|_| !self.jam.active()).cloned() else {
            return;
        };
        let p = theme::p();
        let mut on = self.has_own_sound();
        ui.add_space(10.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        let fill = if on {
            theme::mix(p.popup, p.accent, 0.16)
        } else {
            p.surface
        };
        ui.painter().rect_filled(r, theme::r(4.0, 12.0), fill);
        let icon = Rect::from_center_size(pos2(r.left() + 21.0, r.center().y), vec2(15.0, 17.0));
        icons::paint(ui.painter(), Icon::Pin, icon, if on { p.accent } else { p.text });
        let x = r.left() + 40.0;
        let w = r.width() - 40.0 - 68.0;
        let title = t!("Bu şarkı hep böyle çalsın", "Always play this song like this");
        let g = one_line(ui, title, theme::bold(13.0), p.text, w);
        ui.painter().galley(pos2(x, r.top() + 6.0), g, p.text);
        let sub = if on {
            format!("{}  ·  {}", t.title(), Sound::of(&self.settings).summary())
        } else {
            t!(
                "Hız, efektler ve ekolayzer yalnızca ona özel kalır",
                "Speed, effects and equalizer are kept just for it"
            )
            .to_owned()
        };
        let g = one_line(ui, &sub, theme::regular(12.0), p.secondary, w);
        ui.painter().galley(pos2(x, r.top() + 24.0), g, p.secondary);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r.shrink2(vec2(12.0, 0.0)))
                .layout(Layout::right_to_left(Align::Center)),
        );
        if widgets::toggle(&mut child, &mut on)
            .on_hover_text(t!(
                "Şarkı her çaldığında bu sesle gelir; diğer şarkılar her zamanki sesinle sürer",
                "The song comes back with this sound every time; the others keep your usual one"
            ))
            .changed()
        {
            self.set_own_sound(on);
        }
    }

    /// Ayarlardan açılan liste: kendi sesi olan parçalar
    pub(super) fn own_sounds_window(&mut self, ctx: &egui::Context) {
        if !self.own.list_open {
            return;
        }
        let p = theme::p();
        let list = sounds::list();
        let mut open = !ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut forget: Vec<u64> = Vec::new();
        egui::Window::new(t!("Kendi sesiyle çalan şarkılar", "Songs with their own sound"))
            .id(egui::Id::new("own_sounds"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(430.0);
                ui.add_space(4.0);
                if list.is_empty() {
                    ui.label(
                        RichText::new(t!(
                            "Henüz yok. Bir şarkı çalarken hız ve efektler panelinden “Bu şarkı hep böyle çalsın”ı aç.",
                            "None yet. While a song plays, turn on “Always play this song like this” in the sound panel."
                        ))
                        .color(p.secondary),
                    );
                }
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .min_scrolled_height(360.0)
                    .show(ui, |ui| {
                        for s in &list {
                            let size = vec2(ui.available_width(), 44.0);
                            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let w = r.width() - 90.0;
                            let name = match s.artist.is_empty() {
                                true => s.title.clone(),
                                false => format!("{} — {}", s.title, s.artist),
                            };
                            let g = one_line(ui, &name, theme::bold(13.5), p.text, w);
                            ui.painter().galley(r.min + vec2(2.0, 4.0), g, p.text);
                            let g = one_line(ui, &s.sound.summary(), theme::regular(12.0), p.secondary, w);
                            ui.painter().galley(r.min + vec2(2.0, 23.0), g, p.secondary);
                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(r)
                                    .layout(Layout::right_to_left(Align::Center)),
                            );
                            if widgets::chip(&mut child, t!("Unut", "Forget"), false).clicked() {
                                forget.push(s.id);
                            }
                        }
                    });
                if list.len() > 1 {
                    ui.add_space(8.0);
                    if widgets::pill(ui, t!("Hepsini unut", "Forget all"), false).clicked() {
                        forget = list.iter().map(|s| s.id).collect();
                    }
                }
            });
        for id in forget {
            if self.own_track().is_some_and(|t| t.id == id) {
                self.set_own_sound(false);
            } else {
                sounds::forget(id);
            }
        }
        self.own.list_open = open;
    }
}
