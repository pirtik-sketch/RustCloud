//! Rust, app/queue_panel.rs, sağ "Sıra" paneli — şimdi çalan, sıradakiler; sağ tıkla sıradakine al / kaldır

use super::widgets::{self, one_line};
use super::App;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Frame, Margin, Rect, RichText, Sense};

enum QAct {
    Play(usize),
    Remove(usize),
    MoveNext(usize),
}

impl App {
    pub(super) fn queue_panel(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let mut act: Option<QAct> = None;
        let mut close = false;
        egui::SidePanel::right("queue")
            .exact_width(330.0)
            .resizable(false)
            .frame(Frame::none().fill(p.sidebar).inner_margin(Margin::same(8.0)))
            .show(ctx, |ui| {
                Frame::none()
                    .fill(p.bg)
                    .rounding(8.0)
                    .inner_margin(Margin::same(14.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_height(ui.available_height());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t!("Sıra", "Queue"))
                                    .font(theme::bold(18.0))
                                    .color(p.text),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if icons::button(ui, Icon::Close, 28.0, false).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.add_space(10.0);
                        let Some(cur) = self.cur else {
                            ui.label(
                                RichText::new(t!(
                                    "Sıra boş. Bir parça çal ya da sağ tıklayıp sıraya ekle.",
                                    "The queue is empty. Play a track or right-click one to add it."
                                ))
                                .color(p.secondary),
                            );
                            return;
                        };
                        ui.label(
                            RichText::new(t!("Şimdi çalıyor", "Now playing"))
                                .font(theme::bold(14.0))
                                .color(p.text),
                        );
                        ui.add_space(4.0);
                        if let Some(a) = self.queue_row(ui, cur, true) {
                            act = Some(a);
                        }
                        ui.add_space(12.0);
                        let label = if self.shuffle {
                            t!("Sıradaki (karışık)", "Next up (shuffled)")
                        } else {
                            t!("Sıradaki", "Next up")
                        };
                        ui.label(RichText::new(label).font(theme::bold(14.0)).color(p.text));
                        ui.add_space(4.0);
                        let upcoming: Vec<usize> = (cur + 1..self.queue.len()).collect();
                        egui::ScrollArea::vertical()
                            .id_salt("queue_list")
                            .auto_shrink(false)
                            .show_rows(ui, 56.0, upcoming.len(), |ui, range| {
                                for k in range {
                                    if let Some(a) = self.queue_row(ui, upcoming[k], false) {
                                        act = Some(a);
                                    }
                                }
                            });
                    });
            });
        if close {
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
            None => {}
        }
    }

    fn queue_row(&mut self, ui: &mut egui::Ui, i: usize, now: bool) -> Option<QAct> {
        let p = theme::p();
        let t = self.queue.get(i)?.clone();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 6.0, p.surface);
        }
        let art = Rect::from_min_size(pos2(rect.left() + 6.0, rect.center().y - 22.0), vec2(44.0, 44.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 4.0, false);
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
