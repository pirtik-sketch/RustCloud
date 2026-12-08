//! Rust, app/queue_panel.rs, "Sıradaki" katmanı — şimdi çalan + sıradakiler; çift tık çal, sağ tık sıradakine al / kaldır

use super::widgets::{self, one_line};
use super::App;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Frame, Margin, Rect, RichText, Sense};

enum QAct {
    Play(usize),
    Remove(usize),
    MoveNext(usize),
    Clear,
    Save,
}

impl App {
    /// SoundCloud'daki "Sıradaki" kutusu: alt çubuğun sağ üstünde açılan katman
    pub(super) fn queue_panel(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let mut act: Option<QAct> = None;
        let mut close = false;
        let screen = ctx.screen_rect();
        let w = 400.0f32.min(screen.width() - 32.0);
        let h = (screen.height() - super::playerbar::BAR_H - 90.0).clamp(200.0, 560.0);
        let pos = pos2(
            screen.right() - w - 16.0,
            screen.bottom() - super::playerbar::BAR_H - h - 8.0,
        );
        egui::Area::new(egui::Id::new("queue_overlay"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::none()
                    .fill(p.card)
                    .stroke(egui::Stroke::new(1.0_f32, p.outline))
                    .rounding(4.0)
                    .shadow(egui::epaint::Shadow {
                        offset: vec2(0.0, 6.0),
                        blur: 18.0,
                        spread: 0.0,
                        color: egui::Color32::from_black_alpha(90),
                    })
                    .inner_margin(Margin::same(0.0))
                    .show(ui, |ui| {
                        ui.set_width(w);
                        ui.set_height(h);
                        // başlık
                        let (hr, _) = ui.allocate_exact_size(vec2(w, 52.0), Sense::hover());
                        ui.painter().text(
                            pos2(hr.left() + 16.0, hr.center().y),
                            egui::Align2::LEFT_CENTER,
                            t!("Sıradaki", "Next up"),
                            theme::bold(17.0),
                            p.text,
                        );
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(hr.shrink2(vec2(10.0, 0.0)))
                                .layout(egui::Layout::right_to_left(egui::Align::Center)),
                        );
                        if icons::button(&mut child, Icon::Close, 28.0, false).clicked() {
                            close = true;
                        }
                        if !self.queue.is_empty()
                            && widgets::pill(&mut child, t!("Listeye kaydet", "Save as playlist"), false)
                                .on_hover_text(t!(
                                    "Sırayı yerel liste olarak kaydet",
                                    "Save the queue as a local playlist"
                                ))
                                .clicked()
                        {
                            act = Some(QAct::Save);
                        }
                        if self.queue.len() > self.cur.map_or(0, |c| c + 1)
                            && widgets::pill(&mut child, t!("Temizle", "Clear"), false).clicked()
                        {
                            act = Some(QAct::Clear);
                        }
                        ui.painter().line_segment(
                            [pos2(hr.left(), hr.bottom()), pos2(hr.right(), hr.bottom())],
                            egui::Stroke::new(1.0_f32, p.outline),
                        );
                        let Some(cur) = self.cur else {
                            ui.add_space(20.0);
                            ui.horizontal(|ui| {
                                ui.add_space(16.0);
                                ui.label(
                                    RichText::new(t!(
                                        "Sıra boş. Bir parça çal ya da sağ tıklayıp sıraya ekle.",
                                        "The queue is empty. Play a track or right-click one to add it."
                                    ))
                                    .color(p.secondary),
                                );
                            });
                            return;
                        };
                        let all: Vec<usize> = (cur..self.queue.len()).collect();
                        egui::ScrollArea::vertical()
                            .id_salt("queue_list")
                            .auto_shrink(false)
                            .show_rows(ui, 52.0, all.len(), |ui, range| {
                                for k in range {
                                    if let Some(a) = self.queue_row(ui, all[k], k == 0) {
                                        act = Some(a);
                                    }
                                }
                            });
                    });
            });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.queue_open = false;
        }
        match act {
            Some(QAct::Play(i)) => {
                if self.queue[i].is_playable() {
                    self.start(i);
                }
            }
            Some(QAct::Remove(i)) => self.remove_from_queue(i),
            Some(QAct::MoveNext(i)) => {
                if let Some(c) = self.cur {
                    if i > c + 1 {
                        let q = std::sync::Arc::make_mut(&mut self.queue);
                        let t = q.remove(i);
                        q.insert(c + 1, t);
                    }
                }
            }
            Some(QAct::Save) => {
                let tracks: Vec<crate::sc::Track> =
                    self.queue.iter().filter(|t| t.is_playable()).cloned().collect();
                self.local_dialog = Some(super::LocalDialog::New {
                    name: String::new(),
                    tracks,
                });
            }
            Some(QAct::Clear) => {
                if let Some(c) = self.cur {
                    std::sync::Arc::make_mut(&mut self.queue).truncate(c + 1);
                }
            }
            None => {}
        }
    }

    fn queue_row(&mut self, ui: &mut egui::Ui, i: usize, now: bool) -> Option<QAct> {
        let p = theme::p();
        let t = self.queue.get(i)?.clone();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
        let rect = rect.shrink2(vec2(8.0, 2.0));
        if resp.hovered() {
            ui.painter().rect_filled(rect, 3.0, p.surface);
        }
        let art = Rect::from_min_size(pos2(rect.left() + 6.0, rect.center().y - 20.0), vec2(40.0, 40.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 0.0, false);
        let tx = art.right() + 10.0;
        let w = rect.right() - tx - 8.0;
        let c = if now {
            p.accent
        } else if t.is_playable() {
            p.text
        } else {
            p.faint
        };
        ui.painter().galley(
            pos2(tx, rect.center().y - 17.0),
            one_line(ui, t.title(), theme::regular(14.0), c, w),
            c,
        );
        ui.painter().galley(
            pos2(tx, rect.center().y + 3.0),
            one_line(ui, t.artist(), theme::regular(12.0), p.secondary, w),
            p.secondary,
        );
        let mut out = None;
        if resp.double_clicked() && !now {
            out = Some(QAct::Play(i));
        }
        if !now {
            resp.context_menu(|ui| {
                if ui.button(t!("Çal", "Play")).clicked() {
                    out = Some(QAct::Play(i));
                    ui.close_menu();
                }
                if ui.button(t!("Sıradaki yap", "Play next")).clicked() {
                    out = Some(QAct::MoveNext(i));
                    ui.close_menu();
                }
                if ui.button(t!("Sıradan kaldır", "Remove from queue")).clicked() {
                    out = Some(QAct::Remove(i));
                    ui.close_menu();
                }
            });
        }
        out
    }
}
