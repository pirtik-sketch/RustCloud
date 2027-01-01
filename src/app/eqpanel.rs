//! Rust, app/eqpanel.rs, sağ alttaki ses paneli — "Ekolayzer" (sürüklenen eğri, hazır ayarlar, kendi ayarların) ve
//! "Efektler" (hız, ton, vokal kısma, yankı, 8D, seviye eşitleme) sekmeleri; "Ortam" sekmesi airpanel.rs'te,
//! kulaklık seçimi phones.rs'te

use super::widgets;
use super::App;
use crate::eq::{EqConfig, BANDS_HZ, BAND_LABELS, MAX_DB, PRESETS};
use crate::i18n;
use crate::icons::{self, Icon};
use crate::settings::EqPreset;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Align2, Id, Layout, Pos2, Rect, RichText, Sense, Stroke};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum SoundTab {
    Eq,
    Fx,
    /// ortam sesleri (airpanel.rs)
    Air,
}

const W: f32 = 470.0;
const F_LO: f32 = 22.0;
const F_HI: f32 = 20_000.0;

/// Frekans → grafikteki yatay konum (logaritmik), 0..1
fn freq_x(hz: f32) -> f32 {
    (hz / F_LO).ln() / (F_HI / F_LO).ln()
}

impl App {
    pub(super) fn toggle_sound(&mut self, tab: SoundTab) {
        self.phones_pick = None;
        self.sound = if self.sound == Some(tab) { None } else { Some(tab) };
    }

    pub(super) fn sound_panel(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.sound else { return };
        let screen = ctx.screen_rect();
        let mut next = Some(tab);
        egui::Area::new(Id::new("sound_panel"))
            .anchor(
                Align2::RIGHT_BOTTOM,
                vec2(-14.0, -super::playerbar::bar_h() - 10.0),
            )
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                widgets::popup_frame()
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.set_width(W.min(screen.width() - 60.0));
                        widgets::hrow(ui, 32.0, |ui| {
                            for (t, name) in [
                                (SoundTab::Eq, t!("Ekolayzer", "Equalizer")),
                                (SoundTab::Fx, t!("Hız ve efektler", "Speed & effects")),
                                (SoundTab::Air, t!("Ortam", "Ambience")),
                            ] {
                                if widgets::chip(ui, name, t == tab).clicked() {
                                    next = Some(t);
                                    self.phones_pick = None;
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icons::button(ui, Icon::Close, 26.0, false).clicked() {
                                    next = None;
                                }
                                if tab == SoundTab::Eq {
                                    let mut on = self.settings.eq.enabled;
                                    if widgets::toggle(ui, &mut on)
                                        .on_hover_text(t!("Ekolayzeri aç/kapat", "Equalizer on/off"))
                                        .changed()
                                    {
                                        self.settings.eq.enabled = on;
                                        self.eq_changed();
                                        self.save_settings();
                                    }
                                }
                                if tab == SoundTab::Air {
                                    let mut on = self.settings.air_on;
                                    if widgets::toggle(ui, &mut on)
                                        .on_hover_text(t!("Ortam seslerini aç/kapat", "Ambience on/off"))
                                        .changed()
                                    {
                                        self.settings.air_on = on;
                                        self.save_settings();
                                    }
                                }
                            });
                        });
                        ui.add_space(12.0);
                        // küçük pencerede sığmayan kısım kaydırılır
                        let room = screen.height() - super::playerbar::bar_h() - 100.0;
                        egui::ScrollArea::vertical()
                            .id_salt("sound_scroll")
                            .max_height(room)
                            .min_scrolled_height(room)
                            .show(ui, |ui| match tab {
                                SoundTab::Eq if self.phones_pick.is_some() => self.phones_view(ui),
                                SoundTab::Eq => self.eq_tab(ui),
                                SoundTab::Fx => self.fx_tab(ui),
                                SoundTab::Air => self.air_tab(ui),
                            });
                    });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.phones_pick.take().is_none() {
            next = None;
        }
        self.sound = next;
    }

    pub(super) fn eq_changed(&mut self) {
        self.eq_touched = true;
        if !self.tune_own() {
            self.eq.set(self.settings.eq);
        }
    }

    /// Ses başka bir çıkışa geçtiyse (kulaklık takıldı gibi) oranın ekolayzerini yükle
    pub(super) fn sync_eq_device(&mut self) {
        let Some(name) = self.pstat.device.clone() else {
            return;
        };
        if self.out_device.as_ref() == Some(&name) {
            return;
        }
        let touched = self.out_device.is_none() && self.eq_touched;
        self.out_device = Some(name.clone());
        self.sync_phones();
        if !self.settings.eq_per_device {
            return;
        }
        match self.settings.eq_of(&name).filter(|_| !touched) {
            Some(eq) if eq == self.usual_sound().eq => {}
            Some(eq) => {
                self.set_usual_eq(eq);
                self.save_settings();
                self.notify(tf!("Ekolayzer: {}", "Equalizer: {}", name), false);
            }
            // yeni çıkış: şimdiki ayarla başlar, değiştirince ona özel kalır
            None => self.save_settings(),
        }
    }

    fn set_eq_per_device(&mut self, on: bool) {
        self.settings.eq_per_device = on;
        let saved = self.out_device.clone().and_then(|d| self.settings.eq_of(&d));
        if let (true, Some(eq)) = (on, saved) {
            self.set_usual_eq(eq);
        }
        self.save_settings();
    }

    /// Hazır ya da kullanıcı ayarını uygula; ekolayzer kapalıysa açar
    pub(super) fn eq_apply(&mut self, gains: [f32; 10], preamp: f32) {
        self.settings.eq.gains_db = gains;
        self.settings.eq.preamp_db = preamp;
        self.settings.eq.enabled = true;
        self.eq_changed();
        self.save_settings();
    }

    fn eq_tab(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        self.eq_graph(ui);
        ui.add_space(8.0);
        self.phones_row(ui);
        ui.add_space(10.0);
        // hazır ayarlar: tek tık
        let same =
            |g: &[f32; 10], c: &EqConfig| g.iter().zip(c.gains_db.iter()).all(|(a, b)| (a - b).abs() < 0.05);
        let cfg = self.settings.eq;
        let mut apply: Option<([f32; 10], f32)> = None;
        let mut delete: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (tr, en, g) in PRESETS.iter() {
                let name = if i18n::en() { en } else { tr };
                if widgets::chip(ui, name, cfg.enabled && same(g, &cfg)).clicked() {
                    apply = Some((*g, 0.0));
                }
            }
            for (i, u) in self.settings.eq_user.iter().enumerate() {
                let r = widgets::chip(
                    ui,
                    &format!("★ {}", u.name),
                    cfg.enabled && same(&u.gains_db, &cfg) && (u.preamp_db - cfg.preamp_db).abs() < 0.05,
                )
                .on_hover_text(t!("Sağ tık: sil", "Right-click: delete"));
                if r.clicked() {
                    apply = Some((u.gains_db, u.preamp_db));
                }
                r.context_menu(|ui| {
                    if ui.button(t!("Bu ayarı sil", "Delete this preset")).clicked() {
                        delete = Some(i);
                        ui.close_menu();
                    }
                });
            }
        });
        if let Some((g, pre)) = apply {
            self.eq_apply(g, pre);
        }
        if let Some(i) = delete {
            self.settings.eq_user.remove(i);
            self.save_settings();
        }
        ui.add_space(12.0);
        // ön kazanç + patlamayı önle
        widgets::hrow(ui, 30.0, |ui| {
            ui.label(RichText::new(t!("Ön kazanç", "Preamp")).size(13.0).color(p.text));
            ui.spacing_mut().slider_width = 130.0;
            ui.spacing_mut().interact_size.y = 28.0; // değer kutusu kaydırıcıyla aynı hizada
            let s = ui.add_enabled(
                !self.settings.eq.safe,
                egui::Slider::new(&mut self.settings.eq.preamp_db, -MAX_DB..=MAX_DB)
                    .suffix(" dB")
                    .fixed_decimals(1),
            );
            if s.changed() {
                self.eq_changed();
            }
            if s.drag_stopped() {
                self.save_settings();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut safe = self.settings.eq.safe;
                if widgets::toggle(ui, &mut safe).changed() {
                    self.settings.eq.safe = safe;
                    self.eq_changed();
                    self.save_settings();
                }
                ui.label(
                    RichText::new(t!("Patlamayı önle", "Prevent clipping"))
                        .size(13.0)
                        .color(p.text),
                )
                .on_hover_text(t!(
                    "Yükseltilen bantlar kadar genel sesi kısar",
                    "Lowers the overall level by as much as the bands are boosted"
                ));
            });
        });
        ui.add_space(4.0);
        widgets::hrow(ui, 30.0, |ui| {
            ui.label(
                RichText::new(t!("Her çıkışa ayrı ekolayzer", "Separate equalizer per output"))
                    .size(13.0)
                    .color(p.text),
            )
            .on_hover_text(t!(
                "Kulaklık, hoparlör, araba… Çıkış değişince kendi ayarı kendiliğinden gelir",
                "Headphones, speakers, car… Each output's own setting comes back by itself"
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut on = self.settings.eq_per_device;
                if widgets::toggle(ui, &mut on).changed() {
                    self.set_eq_per_device(on);
                }
                if let Some(d) = self.out_device.clone().filter(|_| on) {
                    let w = (ui.available_width() - 10.0).max(40.0);
                    let g = widgets::one_line(ui, &d, theme::regular(12.0), p.secondary, w);
                    ui.add_space(4.0);
                    ui.label(g);
                }
            });
        });
        self.own_row(ui);
        ui.add_space(8.0);
        // kendi ayarını kaydet
        widgets::hrow(ui, 34.0, |ui| {
            let id = Id::new("eq_name");
            let mut name: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            let edit = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .hint_text(t!("Bu ayara ad ver…", "Name this setting…"))
                    .margin(vec2(10.0, 7.0))
                    .desired_width(210.0),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ok = !name.trim().is_empty();
            let save = widgets::pill(ui, t!("Kaydet", "Save"), false).clicked() || enter;
            if save && ok {
                let n = name.trim().to_owned();
                let e = self.settings.eq;
                self.settings.eq_user.retain(|u| u.name != n);
                self.settings.eq_user.push(EqPreset {
                    name: n,
                    preamp_db: e.preamp_db,
                    gains_db: e.gains_db,
                });
                self.save_settings();
                name.clear();
            }
            ui.data_mut(|d| d.insert_temp(id, name));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::pill(ui, t!("Sıfırla", "Reset"), false).clicked() {
                    self.settings.eq.gains_db = [0.0; 10];
                    self.settings.eq.preamp_db = 0.0;
                    self.eq_changed();
                    self.save_settings();
                }
            });
        });
    }

    /// Eğri: noktaları yukarı-aşağı sürükle, çift tıkla sıfırla; arkada canlı spektrum
    fn eq_graph(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), 200.0), Sense::hover());
        let pt = ui.painter().clone();
        pt.rect_filled(full, theme::r(4.0, 12.0), p.surface);
        let g = Rect::from_min_max(full.min + vec2(34.0, 16.0), full.max - vec2(14.0, 24.0));
        let y_of = |db: f32| g.center().y - db / MAX_DB * g.height() / 2.0;
        let x_of = |hz: f32| g.left() + freq_x(hz) * g.width();
        let cfg = self.settings.eq;
        let on = cfg.enabled;
        let accent = if on { p.accent } else { p.faint };
        for db in [-12.0f32, -6.0, 0.0, 6.0, 12.0] {
            let c = if db == 0.0 {
                p.faint
            } else {
                theme::fade(p.outline, 0.9)
            };
            pt.hline(g.x_range(), y_of(db), Stroke::new(1.0_f32, c));
            pt.text(
                pos2(g.left() - 7.0, y_of(db)),
                Align2::RIGHT_CENTER,
                if db > 0.0 {
                    format!("+{db:.0}")
                } else {
                    format!("{db:.0}")
                },
                theme::regular(10.0),
                p.secondary,
            );
        }
        // canlı spektrum (çalarken)
        if self.is_playing() {
            let n = self.viz_bands.len().max(1) as f32;
            let bw = g.width() / n;
            for (i, v) in self.viz_bands.iter().enumerate() {
                let h = v.clamp(0.0, 1.0) * g.height();
                let x = g.left() + i as f32 * bw;
                pt.rect_filled(
                    Rect::from_min_max(pos2(x + 1.0, g.bottom() - h), pos2(x + bw - 1.0, g.bottom())),
                    1.0,
                    theme::fade(accent, 0.16),
                );
            }
        }
        if let Some(x) = self.phones_now() {
            let at = |f: f32, db: f32| pos2(x_of(f), y_of(db.clamp(-MAX_DB, MAX_DB)));
            let corner = pos2(g.right(), full.top() + 9.0);
            super::phones::phones_curve(&pt, corner, x, at, |k| F_LO * (F_HI / F_LO).powf(k));
        }
        // eğri + altındaki dolgu
        let steps = 96;
        let pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let f = F_LO * (F_HI / F_LO).powf(i as f32 / steps as f32);
                pos2(x_of(f), y_of(cfg.response_db(f).clamp(-MAX_DB, MAX_DB)))
            })
            .collect();
        let zero = y_of(0.0);
        let mut mesh = egui::Mesh::default();
        for q in &pts {
            let k = ((q.y - zero).abs() / (g.height() / 2.0)).clamp(0.0, 1.0);
            mesh.colored_vertex(*q, theme::fade(accent, 0.12 + 0.34 * k));
            mesh.colored_vertex(pos2(q.x, zero), theme::fade(accent, 0.05));
        }
        for i in 0..steps as u32 {
            let k = i * 2;
            mesh.add_triangle(k, k + 1, k + 2);
            mesh.add_triangle(k + 1, k + 3, k + 2);
        }
        pt.add(egui::Shape::mesh(mesh));
        pt.add(egui::Shape::line(pts, Stroke::new(2.0_f32, accent)));
        // bant noktaları
        let mut changed = false;
        let mut done = false;
        for (i, hz) in BANDS_HZ.iter().enumerate() {
            let x = x_of(*hz);
            let db = self.settings.eq.gains_db[i];
            pt.text(
                pos2(x, g.bottom() + 12.0),
                Align2::CENTER_CENTER,
                BAND_LABELS[i],
                theme::regular(10.0),
                p.secondary,
            );
            let col =
                Rect::from_center_size(pos2(x, g.center().y), vec2(g.width() / 10.6, g.height() + 12.0));
            let r = ui
                .interact(col, ui.id().with(("eq_band", i)), Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if r.double_clicked() {
                self.settings.eq.gains_db[i] = 0.0;
                changed = true;
                done = true;
            } else if let Some(q) = r.interact_pointer_pos().filter(|_| r.dragged()) {
                let v = ((g.center().y - q.y) / (g.height() / 2.0) * MAX_DB).clamp(-MAX_DB, MAX_DB);
                // yarım dB'lik adımlar, sıfıra yakınken sıfıra yapış
                let v = (v * 2.0).round() / 2.0;
                if (v - db).abs() > 0.01 {
                    self.settings.eq.gains_db[i] = v;
                    self.settings.eq.enabled = true;
                    changed = true;
                }
            }
            if r.hovered() {
                let wheel = ui.input(|i| i.raw_scroll_delta.y);
                if wheel != 0.0 {
                    let v = (db + wheel.signum() * 0.5).clamp(-MAX_DB, MAX_DB);
                    self.settings.eq.gains_db[i] = v;
                    self.settings.eq.enabled = true;
                    changed = true;
                    done = true;
                    // panel de kaymasın
                    ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
                }
            }
            done |= r.drag_stopped();
            let db = self.settings.eq.gains_db[i];
            let c = pos2(x, y_of(db));
            let hot = r.hovered() || r.dragged();
            pt.line_segment([pos2(x, zero), c], Stroke::new(1.0_f32, theme::fade(accent, 0.5)));
            pt.circle_filled(c, if hot { 8.0 } else { 6.0 }, accent);
            pt.circle_filled(c, if hot { 4.0 } else { 3.0 }, p.popup);
            if hot {
                let up = c.y > g.top() + 26.0;
                let label = format!("{db:+.1} dB");
                let gl = pt.layout_no_wrap(label, theme::bold(11.0), p.text);
                let lr = Rect::from_center_size(
                    c + vec2(0.0, if up { -20.0 } else { 20.0 }),
                    gl.size() + vec2(12.0, 6.0),
                );
                pt.rect_filled(lr, 7.0, p.popup);
                pt.galley(lr.center() - gl.size() / 2.0, gl, p.text);
            }
        }
        if changed {
            self.eq_changed();
        }
        if done {
            self.save_settings();
        }
        if !on {
            pt.text(
                g.center_top() + vec2(0.0, 6.0),
                Align2::CENTER_TOP,
                t!(
                    "Kapalı · bir noktayı sürükleyince açılır",
                    "Off · drag a point to turn it on"
                ),
                theme::regular(11.0),
                p.secondary,
            );
        }
    }

    fn fx_tab(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let now = self.fx_preset_now();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (k, name) in [
                (0u8, t!("Normal", "Normal")),
                (1, "Slowed + reverb"),
                (2, "Nightcore"),
                (3, "8D"),
            ] {
                if widgets::chip(ui, name, now == Some(k)).clicked() {
                    self.fx_preset(k);
                }
            }
        });
        ui.add_space(10.0);
        let mut changed = false;
        let mut done = false;
        // satır: ad, değer, kaydırıcı; ada tıklayınca varsayılana döner
        let mut slider = |ui: &mut egui::Ui,
                          name: &str,
                          tip: &str,
                          v: &mut f32,
                          range: std::ops::RangeInclusive<f32>,
                          step: f64,
                          def: f32,
                          show: &dyn Fn(f32) -> String| {
            widgets::hrow(ui, 26.0, |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (lr, l) = ui.allocate_exact_size(vec2(120.0, 26.0), Sense::click());
                ui.painter().text(
                    lr.left_center(),
                    Align2::LEFT_CENTER,
                    name,
                    theme::regular(13.0),
                    p.text,
                );
                let l = l
                    .on_hover_text(tip)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.spacing_mut().slider_width = (ui.available_width() - 74.0).max(80.0);
                let s = ui.add(
                    egui::Slider::new(v, range)
                        .step_by(step)
                        .show_value(false)
                        .trailing_fill(true),
                );
                let (vr, _) = ui.allocate_exact_size(vec2(58.0, 26.0), Sense::hover());
                ui.painter().text(
                    vr.right_center(),
                    Align2::RIGHT_CENTER,
                    show(*v),
                    theme::bold(12.0),
                    if (*v - def).abs() > 0.001 {
                        p.accent
                    } else {
                        p.secondary
                    },
                );
                changed |= s.changed();
                done |= s.drag_stopped() || (s.changed() && !s.dragged());
                if l.clicked() || s.double_clicked() {
                    *v = def;
                    changed = true;
                    done = true;
                }
            });
        };
        let reset = t!("Ada tıkla: varsayılana dön", "Click the name to reset");
        let s = &mut self.settings;
        if s.pan8d {
            // kulak hızı oran olarak duyar: kaydırıcının her adımı aynı katla hızlandırır
            let from = spin_step(s.pan8d_rate);
            let mut step = from;
            slider(
                ui,
                t!("8D dönüş hızı", "8D spin speed"),
                t!(
                    "Sesin kafanın etrafında bir turu kaç saniyede attığı; sağa çekince hızlanır. Ada tıkla: varsayılana dön",
                    "Seconds per lap around your head; right is faster. Click the name to reset"
                ),
                &mut step,
                -2.0..=3.0,
                0.1,
                0.0,
                &|v| {
                    let lap = 1.0 / spin_rate(v);
                    if lap < 9.95 {
                        tf!("{} sn", "{} s", format!("{lap:.1}"))
                    } else {
                        tf!("{} sn", "{} s", format!("{lap:.0}"))
                    }
                },
            );
            if step != from {
                s.pan8d_rate = spin_rate(step);
            }
        }
        slider(
            ui,
            t!("Hız", "Speed"),
            reset,
            &mut s.speed,
            0.5..=2.0,
            0.05,
            1.0,
            &|v| format!("{v:.2}x"),
        );
        slider(
            ui,
            t!("Ton", "Pitch"),
            reset,
            &mut s.pitch,
            -12.0..=12.0,
            1.0,
            0.0,
            &|v| {
                if v == 0.0 {
                    "0".into()
                } else {
                    tf!("{:+.0} yarım", "{:+.0} st", v)
                }
            },
        );
        let pct = |v: f32| tf!("%{:.0}", "{:.0}%", v * 100.0);
        slider(
            ui,
            t!("Vokal kısma", "Vocal cut"),
            t!(
                "Ortadaki sesi (çoğunlukla vokal) kısar; stereo karışıma göre sonuç değişir",
                "Lowers the centre of the mix (mostly vocals); results depend on the recording"
            ),
            &mut s.vocal_cut,
            0.0..=1.0,
            0.05,
            0.0,
            &pct,
        );
        slider(
            ui,
            t!("Yankı", "Reverb"),
            reset,
            &mut s.reverb,
            0.0..=1.0,
            0.05,
            0.0,
            &pct,
        );
        slider(
            ui,
            t!("Oda", "Room"),
            t!("Yankının büyüklüğü", "Size of the reverb"),
            &mut s.room,
            0.0..=1.0,
            0.05,
            0.6,
            &pct,
        );
        let side = |v: f32| match (v * 100.0).round() as i32 {
            0 => t!("orta", "centre").to_owned(),
            n if n < 0 => tf!("sol %{}", "left {}%", -n),
            n => tf!("sağ %{}", "right {}%", n),
        };
        slider(
            ui,
            t!("Denge", "Balance"),
            t!("Sesi sola ya da sağa yaslar", "Leans the sound left or right"),
            &mut s.balance,
            -1.0..=1.0,
            0.05,
            0.0,
            &side,
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let s = &mut self.settings;
            for (on, name, tip) in [
                (
                    &mut s.keep_pitch,
                    t!("Tonu koru", "Keep pitch"),
                    t!(
                        "Hız yalnızca tempoyu değiştirir; kapalıyken plak gibi incelir/kalınlaşır",
                        "Speed changes only the tempo; off = like a record"
                    ),
                ),
                (
                    &mut s.pan8d,
                    t!("8D ses", "8D audio"),
                    t!(
                        "Ses kafanın etrafında döner; kulaklıkla dinle",
                        "The sound circles your head; use headphones"
                    ),
                ),
                (
                    &mut s.normalize,
                    t!("Ses seviyesini eşitle", "Even out volume"),
                    t!(
                        "Kısık ve gürültülü parçalar aynı yükseklikte çalar",
                        "Quiet and loud tracks play at the same level"
                    ),
                ),
                (
                    &mut s.skip_silence,
                    t!("Sondaki sessizliği atla", "Skip silent endings"),
                    t!(
                        "Parçanın sonunda ses bitince sıradakine geçer",
                        "Moves on when the music ends before the track does"
                    ),
                ),
            ] {
                if widgets::chip(ui, name, *on).on_hover_text(tip).clicked() {
                    *on = !*on;
                    changed = true;
                    done = true;
                }
            }
        });
        if changed {
            self.apply_fx();
        }
        if done {
            self.save_settings();
        }
        self.own_row(ui);
    }
}

/// 8D'nin varsayılan dönüşü, tur/sn
const SPIN: f32 = 0.12;

/// 8D: varsayılan hızın kaç kez ikiye katlandığı ↔ tur/sn (-2: 33 sn'de, 3: 1 sn'de bir tur)
fn spin_rate(step: f32) -> f32 {
    SPIN * step.exp2()
}

fn spin_step(rate: f32) -> f32 {
    (rate / SPIN).log2().clamp(-2.0, 3.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spin_speed_round_trips() {
        for k in -20..=30 {
            let step = k as f32 / 10.0;
            assert!((spin_step(spin_rate(step)) - step).abs() < 1e-4);
            // ayar dosyasının kabul ettiği aralıkta
            assert!((0.02..=1.0).contains(&spin_rate(step)));
        }
        assert_eq!(spin_rate(0.0), crate::settings::Settings::default().pan8d_rate);
    }

    #[test]
    fn frequency_axis() {
        assert!(freq_x(F_LO).abs() < 1e-6 && (freq_x(F_HI) - 1.0).abs() < 1e-6);
        // on kat frekans her yerde aynı genişlik
        assert!(((freq_x(1000.0) - freq_x(100.0)) - (freq_x(10_000.0) - freq_x(1000.0))).abs() < 1e-5);
        assert!(BANDS_HZ.iter().all(|f| (0.0..1.0).contains(&freq_x(*f))));
    }
}
