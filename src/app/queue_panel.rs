//! Rust, app/queue_panel.rs, "Sıradaki" — çalan + sıradakiler; sürükleyerek sırala, üstüne gelince kaldır. Aynı liste hem
//! alt çubuğun üstündeki katmanda hem "Şimdi çalıyor" ekranında kullanılır.

use super::quickadd::{drag_sense, DragSrc};
use super::widgets::{self, one_line};
use super::{App, NoticeAct};
use crate::icons::{self, Icon};
use crate::local;
use crate::sc::Track;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Rect, RichText};
use std::sync::Arc;

const ROW: f32 = 54.0;

enum QAct {
    Play(usize),
    Remove(usize),
    MoveNext(usize),
}

impl App {
    /// Alt çubuğun sağ üstünde açılan katman
    pub(super) fn queue_panel(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let bar = super::playerbar::bar_h();
        let w = 410.0f32.min(screen.width() - 32.0);
        let h = (screen.height() - bar - 90.0).clamp(200.0, 600.0);
        let pos = pos2(screen.right() - w - 14.0, screen.bottom() - bar - h - 10.0);
        let mut close = false;
        egui::Area::new(egui::Id::new("queue_overlay"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                widgets::popup_frame()
                    .inner_margin(egui::Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.set_width(w - 24.0);
                        ui.set_height(h - 24.0);
                        widgets::hrow(ui, 30.0, |ui| {
                            ui.label(
                                RichText::new(t!("Sıradaki", "Next up"))
                                    .font(theme::bold(17.0))
                                    .color(theme::p().text),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                close = icons::button(ui, Icon::Close, 28.0, false).clicked();
                            });
                        });
                        ui.add_space(6.0);
                        self.queue_list(ui);
                    });
            });
        if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.queue_open = false;
        }
    }

    /// Araç satırı + sürüklenebilir liste
    pub(super) fn queue_list(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let left = self.queue.len().saturating_sub(self.cur.map_or(0, |c| c + 1));
        let total: u64 = self
            .queue
            .iter()
            .skip(self.cur.map_or(0, |c| c + 1))
            .map(Track::duration_ms)
            .sum();
        widgets::hrow(ui, 32.0, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // dar katmanda düğmelere yer kalsın
            let text = if ui.available_width() > 430.0 {
                tf!("{} parça · {} dk", "{} tracks · {} min", left, total / 60_000)
            } else {
                tf!("{} parça", "{} tracks", left)
            };
            ui.label(RichText::new(text).size(12.0).color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if left > 0
                    && widgets::chip(ui, t!("Temizle", "Clear"), false)
                        .on_hover_text(t!("Sıradakileri kaldır", "Remove everything up next"))
                        .clicked()
                {
                    self.clear_upcoming();
                }
                if !self.queue.is_empty()
                    && widgets::chip(ui, t!("Listeye kaydet", "Save as playlist"), false).clicked()
                {
                    let tracks = self.queue.to_vec();
                    self.local_dialog = Some(super::LocalDialog::New {
                        name: String::new(),
                        tracks,
                    });
                }
                let smart = self.shuffle && self.settings.smart_shuffle;
                if widgets::chip(ui, t!("Akıllı karıştır", "Smart shuffle"), smart)
                    .on_hover_text(t!(
                        "Sırayı karıştırır ve araya çalana benzer parçalar koyar",
                        "Shuffles the queue and mixes in tracks like the one playing"
                    ))
                    .clicked()
                {
                    self.set_smart_shuffle(!smart);
                }
            });
        });
        self.origin_row(ui);
        ui.add_space(6.0);
        self.dj_row(ui);
        let Some(cur) = self.cur else {
            ui.add_space(14.0);
            ui.label(
                RichText::new(t!(
                    "Sıra boş. Bir parça çal ya da sağ tıklayıp sıraya ekle.",
                    "The queue is empty. Play a track or right-click one to add it."
                ))
                .color(p.secondary),
            );
            return;
        };
        let n = self.queue.len() - cur;
        let mut act: Option<QAct> = None;
        egui::ScrollArea::vertical()
            .id_salt("queue_list")
            .auto_shrink(false)
            .show_viewport(ui, |ui, vp| {
                ui.set_height(n as f32 * ROW + 8.0);
                let origin = ui.max_rect().min;
                let w = ui.max_rect().width();
                let first = (vp.min.y / ROW).floor().max(0.0) as usize;
                let last = ((vp.max.y / ROW).ceil().max(0.0) as usize).min(n);
                for k in first..last {
                    let r = Rect::from_min_size(origin + vec2(0.0, k as f32 * ROW), vec2(w, ROW));
                    if let Some(a) = self.queue_row(ui, r, cur + k, k == 0) {
                        act = Some(a);
                    }
                }
                let rows = Rect::from_min_size(origin, vec2(w, n as f32 * ROW));
                self.drop_in_queue(ui, rows, cur, n);
            });
        match act {
            Some(QAct::Play(i)) => {
                if self.queue.get(i).is_some_and(Track::is_playable) {
                    self.start(i);
                }
            }
            Some(QAct::Remove(i)) => self.remove_from_queue(i),
            Some(QAct::MoveNext(i)) => self.move_in_queue(i, cur + 1),
            None => {}
        }
    }

    fn clear_upcoming(&mut self) {
        let (old, cur) = (self.queue.clone(), self.cur);
        if let Some(c) = cur {
            Arc::make_mut(&mut self.queue).truncate(c + 1);
            self.notify_with(
                t!("Sıra temizlendi", "Queue cleared"),
                vec![(t!("Geri al", "Undo"), NoticeAct::UndoQueue(old, cur))],
            );
        }
    }

    /// Sıradaki parçayı `to` aralığına taşı (çalan parçanın önüne geçemez)
    fn move_in_queue(&mut self, from: usize, to: usize) {
        let Some(c) = self.cur else { return };
        if from <= c || from >= self.queue.len() {
            return;
        }
        let to = to.max(c + 1);
        local::move_item(Arc::make_mut(&mut self.queue), from, to);
    }

    /// Bırakma çizgisi ve bırakınca taşıma/ekleme (başka sayfadan sürüklenen parça da olur)
    fn drop_in_queue(&mut self, ui: &egui::Ui, rows: Rect, cur: usize, n: usize) {
        let Some(d) = self.drag.clone() else { return };
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return;
        };
        if !ui.clip_rect().contains(pos) {
            return;
        }
        // 0 = çalan satırın önü; en erken onun ardına
        let k = (((pos.y - rows.top()) / ROW).round().max(1.0) as usize).min(n);
        let y = rows.top() + k as f32 * ROW;
        ui.painter().line_segment(
            [pos2(rows.left() + 4.0, y), pos2(rows.right() - 4.0, y)],
            egui::Stroke::new(2.0_f32, theme::p().accent),
        );
        if ui.input(|i| i.pointer.any_down()) {
            return;
        }
        self.drag = None;
        match d.src {
            DragSrc::Queue(from) => self.move_in_queue(from, cur + k),
            _ => {
                let q = Arc::make_mut(&mut self.queue);
                q.insert((cur + k).min(q.len()), d.track);
            }
        }
    }

    fn queue_row(&mut self, ui: &mut egui::Ui, rect: Rect, i: usize, now: bool) -> Option<QAct> {
        let p = theme::p();
        let t = self.queue.get(i)?.clone();
        let id = ui.id().with(("qrow", i));
        let resp = ui.interact(rect, id, drag_sense(ui));
        let rect = rect.shrink2(vec2(0.0, 2.0));
        if !now {
            self.drag_source(&resp, &t, DragSrc::Queue(i));
        }
        let hov = ui.rect_contains_pointer(rect) && self.drag.is_none();
        if hov || now {
            ui.painter().rect_filled(
                rect,
                theme::r(3.0, 10.0),
                if hov { p.surface_hi } else { p.surface },
            );
        }
        let art = Rect::from_min_size(pos2(rect.left() + 6.0, rect.center().y - 20.0), vec2(40.0, 40.0));
        let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 0.0, false);
        if now {
            ui.painter().rect_filled(
                art,
                widgets::art_radius(art, 0.0),
                egui::Color32::from_black_alpha(130),
            );
            widgets::eq_bars(
                ui.painter(),
                art.shrink(12.0),
                ui.input(|i| i.time),
                p.accent,
                self.is_playing(),
            );
        }
        let mixed = self.mixed_in.contains(&t.id);
        let tx = art.right() + 10.0;
        let right = if hov && !now {
            92.0
        } else if mixed {
            30.0
        } else {
            10.0
        };
        let w = rect.right() - tx - right;
        let c = if now {
            p.accent
        } else if t.is_playable() {
            p.text
        } else {
            p.faint
        };
        ui.painter().galley(
            pos2(tx, rect.center().y - 17.0),
            one_line(ui, t.title(), theme::bold(13.5), c, w),
            c,
        );
        ui.painter().galley(
            pos2(tx, rect.center().y + 3.0),
            match self.added_tag(t.id) {
                Some(who) => {
                    let text = format!("{who}  ·  {}", t.artist());
                    one_line(ui, &text, theme::regular(12.0), p.accent, w)
                }
                None => one_line(ui, t.artist(), theme::regular(12.0), p.secondary, w),
            },
            p.secondary,
        );
        let mut out = None;
        let mut on_icon = false;
        if hov && !now {
            let slot = |k: f32| {
                Rect::from_center_size(
                    pos2(rect.right() - 16.0 - k * 27.0, rect.center().y),
                    vec2(26.0, 26.0),
                )
            };
            let x = widgets::hit_icon(ui, slot(0.0), id.with("x"), Icon::Close, p.secondary, p.text)
                .on_hover_text(t!("Sıradan kaldır", "Remove from queue"));
            if x.clicked() {
                out = Some(QAct::Remove(i));
            }
            on_icon |= x.hovered();
            on_icon |= self.add_button(ui, slot(1.0), &t, id.with("add"), false);
            icons::paint(ui.painter(), Icon::Drag, slot(2.0).shrink(6.0), p.faint);
        } else if mixed {
            icons::paint(
                ui.painter(),
                Icon::Sparkle,
                Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(13.0, 13.0)),
                p.accent,
            );
        }
        if !now {
            resp.context_menu(|ui| {
                ui.set_min_width(200.0);
                for (text, a) in [
                    (t!("Çal", "Play"), QAct::Play(i)),
                    (t!("Sıradaki yap", "Play next"), QAct::MoveNext(i)),
                    (t!("Sıradan kaldır", "Remove from queue"), QAct::Remove(i)),
                ] {
                    if ui.button(text).clicked() {
                        out = Some(a);
                        ui.close_menu();
                    }
                }
            });
            if resp.clicked() && !on_icon && out.is_none() {
                out = Some(QAct::Play(i));
            }
        }
        out
    }
}
