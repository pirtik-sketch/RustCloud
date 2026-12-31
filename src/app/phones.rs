//! Rust, app/phones.rs, kulaklığını seç — ses panelinde kulaklık arama, takılı olanı tanıma ve düzeltmeyi aç/kapat.
//! Düzeltme ses çıkışına bağlıdır: hoparlöre geçince kendiliğinden kalkar, kulaklık takılınca geri gelir.

use super::widgets::{self, one_line};
use super::App;
use crate::headphones::{self, Model, Phones};
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Align2, Layout, Rect, RichText, Sense};

/// Bir aramada gösterilen en fazla kulaklık
const SHOWN: usize = 60;

/// Açık seçme ekranı
#[derive(Default)]
pub(super) struct Pick {
    q: String,
    /// hangi yazı için arandı
    done: Option<String>,
    found: Vec<&'static Model>,
    /// çıkışın adından tanınanlar
    guess: Vec<&'static Model>,
}

impl App {
    /// Şu anki ses çıkışındaki kulaklık
    pub(super) fn phones_now(&self) -> Option<&Phones> {
        let device = self.out_device.as_deref().unwrap_or_default();
        self.settings.phones.iter().find(|p| p.device == device)
    }

    fn phones_mut(&mut self) -> Option<&mut Phones> {
        let device = self.out_device.as_deref().unwrap_or_default();
        self.settings.phones.iter_mut().find(|p| p.device == device)
    }

    /// Çıkışın düzeltmesini ses zincirine ver
    pub(super) fn sync_phones(&mut self) {
        // çalmadan önce seçildiyse ilk bilinen çıkışa bağlanır
        if let Some(d) = self.out_device.as_deref() {
            let known = self.settings.phones.iter().any(|p| p.device == d);
            let loose = self.settings.phones.iter().position(|p| p.device.is_empty());
            if let Some(i) = loose {
                if known {
                    self.settings.phones.remove(i);
                } else {
                    self.settings.phones[i].device = d.to_owned();
                }
                self.save_settings();
            }
        }
        let gains = self.phones_now().filter(|p| p.on).map(|p| p.gains);
        self.eq.set_phones(gains);
    }

    pub(super) fn choose_phones(&mut self, m: &Model) {
        let device = self.out_device.as_deref().unwrap_or_default().to_owned();
        self.settings.phones.retain(|p| p.device != device);
        self.settings.phones.push(Phones {
            device,
            name: m.name.clone(),
            source: m.source.to_owned(),
            gains: m.gains,
            on: true,
        });
        self.sync_phones();
        self.save_settings();
        self.phones_pick = None;
        self.notify(
            tf!(
                "Ses {} için ayarlandı",
                "The sound is now tuned for the {}",
                m.name
            ),
            false,
        );
    }

    fn forget_phones(&mut self) {
        let device = self.out_device.as_deref().unwrap_or_default().to_owned();
        self.settings.phones.retain(|p| p.device != device);
        self.sync_phones();
        self.save_settings();
    }

    pub(super) fn open_phones(&mut self) {
        self.sound = Some(super::eqpanel::SoundTab::Eq);
        self.phones_pick = Some(Pick {
            guess: self
                .out_device
                .as_deref()
                .map(headphones::guess)
                .unwrap_or_default(),
            ..Pick::default()
        });
    }

    /// Ekolayzer sekmesindeki satır: seçili kulaklık ya da seçme düğmesi
    pub(super) fn phones_row(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        ui.painter().rect_filled(r, theme::r(4.0, 12.0), p.surface);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r.shrink2(vec2(12.0, 6.0)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        let ui = &mut child;
        ui.spacing_mut().item_spacing.x = 8.0;
        let now = self.phones_now().cloned();
        let on = now.as_ref().is_some_and(|x| x.on);
        let (ir, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        icons::paint(
            ui.painter(),
            Icon::Headphones,
            ir,
            if on { p.accent } else { p.text },
        );
        ui.add_space(2.0);
        let (mut open, mut forget, mut switch) = (false, false, None);
        let text = |ui: &mut egui::Ui, w: f32, a: &str, b: &str| {
            let (r, resp) = ui.allocate_exact_size(vec2(w.max(60.0), 34.0), Sense::hover());
            let g = one_line(ui, a, theme::bold(13.0), p.text, r.width());
            ui.painter().galley(r.min, g, p.text);
            let g = one_line(ui, b, theme::regular(12.0), p.secondary, r.width());
            ui.painter()
                .galley(pos2(r.left(), r.top() + 17.0), g, p.secondary);
            resp
        };
        match &now {
            None => {
                let w = ui.available_width() - 70.0;
                text(
                    ui,
                    w,
                    t!("Kulaklığını seç", "Pick your headphones"),
                    t!(
                        "6.000 modelden seninkine göre ayarlanır",
                        "Tuned for yours, out of 6,000 models"
                    ),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    open = widgets::chip(ui, t!("Seç", "Pick"), false).clicked();
                });
            }
            Some(x) => {
                let w = ui.available_width() - 178.0;
                text(
                    ui,
                    w,
                    &x.name,
                    &tf!("Düzeltme · ölçen: {}", "Correction · measured by {}", x.source),
                )
                .on_hover_text(t!(
                    "Kulaklığın öne çıkardığı sesleri kısar, eksik bıraktıklarını açar. Açtığı yerler patlamasın diye \
                     ses biraz alçalır.",
                    "Lowers what your headphones exaggerate and lifts what they lack. Everything gets a little quieter \
                     so the lifted parts don't clip."
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    forget = icons::button(ui, Icon::Close, 24.0, false)
                        .on_hover_text(t!("Kulaklığı kaldır", "Remove the headphones"))
                        .clicked();
                    open = widgets::chip(ui, t!("Değiştir", "Change"), false).clicked();
                    let mut v = x.on;
                    if widgets::toggle(ui, &mut v)
                        .on_hover_text(t!("Farkı duymak için aç/kapat", "Switch to hear the difference"))
                        .changed()
                    {
                        switch = Some(v);
                    }
                });
            }
        }
        if let Some(v) = switch {
            if let Some(x) = self.phones_mut() {
                x.on = v;
            }
            self.sync_phones();
            self.save_settings();
        }
        if open {
            self.open_phones();
        }
        if forget {
            self.forget_phones();
        }
    }

    /// Ekolayzerin yerinde açılan arama ekranı
    pub(super) fn phones_view(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let Some(mut pick) = self.phones_pick.take() else {
            return;
        };
        let mut close = false;
        let mut enter = false;
        widgets::hrow(ui, 36.0, |ui| {
            close = icons::button(ui, Icon::Back, 28.0, false)
                .on_hover_text(t!("Ekolayzere dön", "Back to the equalizer"))
                .clicked();
            let field = ui.add(
                egui::TextEdit::singleline(&mut pick.q)
                    .id(egui::Id::new("phones_q"))
                    .hint_text(t!(
                        "Marka ya da model: AirPods Pro, Cloud II…",
                        "Brand or model: AirPods Pro, Cloud II…"
                    ))
                    .margin(vec2(12.0, 8.0))
                    .desired_width(ui.available_width() - 8.0),
            );
            if pick.done.is_none() {
                field.request_focus();
            }
            enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        if pick.done.as_ref() != Some(&pick.q) {
            pick.found = headphones::search(&pick.q, SHOWN);
            pick.done = Some(pick.q.clone());
        }
        ui.add_space(8.0);
        let empty = pick.q.trim().is_empty();
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt("phones_list")
            .auto_shrink(false)
            .max_height(330.0)
            .min_scrolled_height(330.0)
            .show(ui, |ui| {
                let note = |ui: &mut egui::Ui, text: &str| {
                    ui.label(RichText::new(text).size(13.0).color(p.secondary));
                };
                let list = if empty { &pick.guess } else { &pick.found };
                if empty && !list.is_empty() {
                    note(ui, t!("Takılı olan bunlardan biri mi?", "Is one of these plugged in?"));
                    ui.add_space(4.0);
                }
                let now = self.phones_now().map(|x| x.name.clone());
                for m in list {
                    if phones_item(ui, m, now.as_deref() == Some(m.name.as_str())) {
                        chosen = Some(*m);
                    }
                }
                if empty {
                    ui.add_space(8.0);
                    note(
                        ui,
                        t!(
                            "Adını yaz, seç, gerisini ben ayarlarım. Seçtiğin ayar yalnızca bu ses çıkışında çalışır; \
                             hoparlöre geçince kendiliğinden kalkar.",
                            "Type its name and pick it. The correction works only on this output and goes away by itself \
                             on your speakers."
                        ),
                    );
                } else if list.is_empty() {
                    note(
                        ui,
                        t!(
                            "Bulunamadı. Daha kısa yaz; yine çıkmazsa bu kulaklık henüz ölçülmemiş demektir.",
                            "Nothing found. Try fewer words; if it still doesn't show up, nobody has measured it yet."
                        ),
                    );
                }
            });
        ui.add_space(6.0);
        widgets::hrow(ui, 18.0, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new(tf!("{} model ·", "{} models ·", headphones::all().len()))
                    .size(11.5)
                    .color(p.faint),
            );
            ui.hyperlink_to(
                RichText::new(t!("AutoEq projesinden", "from the AutoEq project")).size(11.5),
                "https://github.com/jaakkopasanen/AutoEq",
            );
        });
        if enter && !empty {
            chosen = chosen.or(pick.found.first().copied());
        }
        match chosen {
            Some(m) => self.choose_phones(m),
            None if close => {}
            None => self.phones_pick = Some(pick),
        }
    }
}

fn phones_item(ui: &mut egui::Ui, m: &Model, current: bool) -> bool {
    let p = theme::p();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    if resp.hovered() || current {
        let c = if resp.hovered() { p.surface_hi } else { p.surface };
        ui.painter().rect_filled(r, 8.0, c);
    }
    let source = ui
        .painter()
        .layout_no_wrap(m.source.to_owned(), theme::regular(11.5), p.faint);
    let w = r.width() - source.size().x - 44.0;
    let g = one_line(ui, &m.name, theme::regular(13.5), p.text, w);
    ui.painter()
        .galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, p.text);
    let x = r.right() - 10.0 - source.size().x;
    ui.painter()
        .galley(pos2(x, r.center().y - source.size().y / 2.0), source, p.faint);
    if current {
        let at = Rect::from_center_size(pos2(x - 14.0, r.center().y), vec2(11.0, 11.0));
        icons::paint(ui.painter(), Icon::Check, at, p.accent);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Ekolayzer eğrisinin arkasında kulaklık düzeltmesi (kesikli) ve sağ üstte adı
pub(super) fn phones_curve(
    pt: &egui::Painter,
    corner: egui::Pos2,
    x: &Phones,
    at: impl Fn(f32, f32) -> egui::Pos2,
    hz: impl Fn(f32) -> f32,
) {
    let c = theme::fade(theme::p().text, if x.on { 0.55 } else { 0.2 });
    let line = egui::Stroke::new(1.4_f32, c);
    let pts: Vec<_> = (0..=96)
        .map(|i| {
            let f = hz(i as f32 / 96.0);
            at(f, crate::eq::response(&x.gains, f))
        })
        .collect();
    pt.extend(egui::Shape::dashed_line(&pts, line, 5.0, 4.0));
    let name = t!("kulaklık", "headphones");
    let r = pt.text(corner, Align2::RIGHT_CENTER, name, theme::regular(10.0), c);
    let from = pos2(r.left() - 22.0, corner.y);
    pt.extend(egui::Shape::dashed_line(
        &[from, from + vec2(17.0, 0.0)],
        line,
        5.0,
        4.0,
    ));
}
