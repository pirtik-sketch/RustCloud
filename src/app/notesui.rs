//! Rust, app/notesui.rs, şarkı notları — yazma penceresi, şarkı başlayınca alt çubuğun üstünde çıkan baloncuk, "Şimdi
//! çalıyor"da kapağa iliştirilen kâğıt ve Anılar sayfasındaki raf (bkz. notes.rs)

use super::card::date_text;
use super::pages::{now_unix, Act};
use super::widgets::{self, one_line};
use super::App;
use crate::icons::{self, Icon};
use crate::notes::{self, Notes};
use crate::sc::Track;
use crate::stats;
use crate::theme;
use crate::util::civil;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Rect, RichText, Sense, Shape, Stroke};
use std::time::{Duration, Instant};

/// Baloncuk: şarkı başladıktan ne kadar sonra, ne kadar süre
const LATE: f32 = 0.8;
const STAY: f32 = 10.0;

#[derive(Default)]
pub(super) struct NoteBook {
    pub notes: Notes,
    edit: Option<(Track, String, bool)>,
    /// baloncuğu gösterilen parça
    shown: Option<(u64, Instant)>,
    /// alt çubukta başlığın yeri (baloncuğun kuyruğu oraya bakar)
    pub foot: Option<Rect>,
}

impl NoteBook {
    pub fn load() -> Self {
        Self {
            notes: Notes::load(),
            ..Self::default()
        }
    }
}

/// Kâğıt renkleri
fn paper(id: u64) -> Color32 {
    const SHEETS: [u32; 4] = [0xfff1a6, 0xffd3de, 0xcbf2da, 0xcfe3ff];
    theme::from_u32(SHEETS[(id % 4) as usize])
}

const INK: Color32 = Color32::from_rgb(44, 40, 36);
const SOFT: Color32 = Color32::from_rgb(112, 104, 92);

fn when_text(at: i64) -> String {
    let (y, m, d) = civil((at + stats::local_offset()).div_euclid(86_400));
    format!("{} {y}", date_text(m, d))
}

impl App {
    pub(super) fn note_for(&self, id: u64) -> Option<&str> {
        self.book.notes.get(id).map(|n| n.text.as_str())
    }

    pub(super) fn edit_note(&mut self, t: &Track) {
        let old = self.note_for(t.id).unwrap_or_default().to_owned();
        self.book.edit = Some((t.clone(), old, true));
    }

    /// Çalan parça değişti: notu varsa baloncukla hatırlat
    pub(super) fn sync_note(&mut self) {
        let id = self.current_id();
        if self.book.shown.map(|s| s.0) != id {
            self.book.shown = id.map(|id| (id, Instant::now()));
        }
    }

    pub(super) fn note_window(&mut self, ctx: &egui::Context) {
        let Some((t, text, fresh)) = self.book.edit.as_mut() else {
            return;
        };
        let p = theme::p();
        let had = self.book.notes.get(t.id).is_some();
        let (mut save, mut close, mut wipe) = (false, false, false);
        egui::Window::new(t!("Şarkıya not", "Note on a song"))
            .id(egui::Id::new("note_window"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .fixed_size(vec2(400.0, 0.0))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                let name = format!("{} — {}", t.artist(), t.title());
                let g = one_line(ui, &name, theme::bold(13.5), p.text, 390.0);
                ui.label(g);
                let hint = t!(
                    "Bu şarkı çalınca karşına çıkar. Yalnızca sende durur.",
                    "It pops up whenever this song plays. Only you can see it."
                );
                ui.label(RichText::new(hint).size(12.5).color(p.secondary));
                ui.add_space(8.0);
                let r = ui.add(
                    egui::TextEdit::multiline(text)
                        .hint_text(t!("Bunu onunla dinlemiştik…", "We listened to this together…"))
                        .char_limit(notes::MAX)
                        .margin(egui::Margin::symmetric(10.0, 8.0))
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(fresh) {
                    r.request_focus();
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    save = widgets::accent_button(ui, t!("Kaydet", "Save"))
                        .on_hover_text("Ctrl+Enter")
                        .clicked();
                    close = widgets::pill(ui, t!("Vazgeç", "Cancel"), false).clicked();
                    if had {
                        wipe = widgets::pill(ui, t!("Notu sil", "Delete note"), false).clicked();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let n = format!("{}/{}", text.chars().count(), notes::MAX);
                        ui.label(RichText::new(n).size(12.0).color(p.faint));
                    });
                });
            });
        ctx.input(|i| {
            save |= i.modifiers.command && i.key_pressed(Key::Enter);
            close |= i.key_pressed(Key::Escape);
        });
        if !(save || close || wipe) {
            return;
        }
        let Some((t, text, _)) = self.book.edit.take() else {
            return;
        };
        if save || wipe {
            let text = if wipe { "" } else { text.as_str() };
            self.book.notes.set(&t, text, now_unix());
            self.book.notes.save();
            // kaydedilen not hemen görünsün
            self.book.shown = self.current_id().map(|id| (id, Instant::now()));
            if self.current_id() != Some(t.id) {
                let msg = if text.trim().is_empty() {
                    t!("Not silindi", "Note deleted")
                } else {
                    t!("Not kaydedildi", "Note saved")
                };
                self.notify(msg, false);
            }
        }
    }

    /// Notlu şarkı başlayınca alt çubuğun üstünde
    pub(super) fn note_bubble(&mut self, ctx: &egui::Context) {
        let (Some((id, since)), Some(foot)) = (self.book.shown, self.book.foot) else {
            return;
        };
        let Some(t) = self.current().filter(|t| t.id == id).cloned() else {
            return;
        };
        // "Şimdi çalıyor"da kâğıt olarak zaten kapakta
        let pinned = self.now.open && self.note_sticks();
        if self.mini || self.karaoke.is_some() || self.book.edit.is_some() || pinned {
            return;
        }
        let Some(text) = self.note_for(id).map(str::to_owned) else {
            return;
        };
        let at = since.elapsed().as_secs_f32() - LATE;
        if at < 0.0 {
            return ctx.request_repaint_after(Duration::from_secs_f32(-at));
        }
        if at > STAY {
            return;
        }
        let k = (at / 0.25).min(1.0) * ((STAY - at) / 0.4).clamp(0.0, 1.0);
        let w = 290.0_f32.min(ctx.screen_rect().width() - 40.0);
        let g = ctx.fonts(|f| f.layout(text, theme::regular(13.5), INK, w - 30.0));
        let h = (g.size().y + 22.0).min(150.0);
        let right = (foot.left() + w).min(ctx.screen_rect().right() - 14.0);
        let r = Rect::from_min_size(
            pos2(right - w, foot.top() - h - 16.0 + (1.0 - k) * 8.0),
            vec2(w, h),
        );
        let me = egui::Id::new("note_bubble");
        if !self.is_playing() || widgets::covered(ctx, r, me) {
            // müzik sürünce ya da pencere kapanınca baştan çıksın
            self.book.shown = Some((id, Instant::now() - Duration::from_secs_f32(LATE)));
            return ctx.request_repaint_after(Duration::from_millis(250));
        }
        let (mut edit, mut hide, mut over) = (false, false, false);
        egui::Area::new(me)
            .fixed_pos(r.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.multiply_opacity(k);
                let (r, resp) = ui.allocate_exact_size(r.size(), Sense::click());
                let fill = paper(id);
                let q = ui.painter();
                widgets::shadow(q, r, 12.0, 20.0, 90);
                // kuyruk başlığa bakar
                let x = (foot.left() + 30.0).clamp(r.left() + 20.0, r.right() - 20.0);
                let tail = vec![
                    pos2(x - 9.0, r.bottom() - 1.0),
                    pos2(x + 9.0, r.bottom() - 1.0),
                    pos2(x, r.bottom() + 9.0),
                ];
                ui.ctx().layer_painter(ui.layer_id()).add(Shape::convex_polygon(
                    tail,
                    theme::fade(fill, k),
                    Stroke::NONE,
                ));
                q.rect_filled(r, 12.0, fill);
                q.with_clip_rect(r).galley(r.min + vec2(15.0, 11.0), g, INK);
                let resp = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t!(
                        "Tıkla: düzenle  ·  sağ tık: kapat",
                        "Click to edit  ·  right-click to close"
                    ));
                (edit, hide, over) = (resp.clicked(), resp.secondary_clicked(), resp.hovered());
            });
        if edit {
            self.edit_note(&t);
        } else if hide {
            self.book.shown = Some((id, Instant::now() - Duration::from_secs(60)));
        } else if over && at > 1.0 {
            // okunurken kaybolmasın
            self.book.shown = Some((id, Instant::now() - Duration::from_secs_f32(LATE + 1.0)));
        }
        if !(0.3..STAY - 0.5).contains(&at) {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    /// Kapağın köşesine iliştirilmiş kâğıt
    pub(super) fn note_sticker(&mut self, ui: &mut egui::Ui, cover: Rect, t: &Track) {
        let Some(text) = self.note_for(t.id).map(str::to_owned) else {
            return;
        };
        let w = (cover.width() * 0.42).clamp(120.0, 200.0);
        let size = if text.chars().count() < 60 { 15.0 } else { 13.0 };
        let g = ui.painter().layout(text, theme::regular(size), INK, w - 26.0);
        let h = (g.size().y + 30.0).clamp(64.0, w * 1.05);
        let c = cover.right_bottom() - vec2(w * 0.36, h * 0.42);
        let r = Rect::from_center_size(c, vec2(w, h));
        let resp = ui
            .interact(r, ui.id().with("note_sticker"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Notu düzenle", "Edit the note"));
        let k = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.15);
        let angle = 0.06 * (1.0 - k);
        let q = ui.painter();
        for (d, a) in [(6.0, 30u8), (3.0, 40)] {
            let low = r.translate(vec2(0.0, d));
            widgets::tilted(q, low, 3.0, None, Color32::from_black_alpha(a), c, angle);
        }
        widgets::tilted(q, r, 3.0, None, paper(t.id), c, angle);
        // bant
        let tape = Rect::from_center_size(pos2(c.x, r.top() + 1.0), vec2(w * 0.34, 17.0));
        widgets::tilted(
            q,
            tape,
            1.0,
            None,
            theme::film(Color32::WHITE, 120),
            c,
            angle - 0.0,
        );
        let at = c + egui::emath::Rot2::from_angle(angle) * (r.min + vec2(13.0, 18.0) - c);
        let fits = g.size().y + 26.0 <= h;
        let q = if fits { q.clone() } else { q.with_clip_rect(r) };
        q.add(egui::epaint::TextShape::new(at, g, INK).with_angle(angle));
        if resp.clicked() {
            self.edit_note(t);
        }
    }

    /// Kâğıdın göründüğü görünümler
    pub(super) fn note_sticks(&self) -> bool {
        use crate::settings::NowLook;
        matches!(self.now.look, NowLook::Cover | NowLook::Record)
    }

    /// Anılar sayfasında notlar
    pub(super) fn notes_shelf(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let n = self.book.notes.list().len();
        if n == 0 {
            return;
        }
        self.section_head(ui, t!("Notların", "Your notes"), None);
        self.carousel(ui, "notes", vec2(220.0, 190.0), n, |s, ui, r, i| {
            let Some(x) = s.book.notes.list().get(i).cloned() else {
                return;
            };
            let r = r.shrink2(vec2(3.0, 8.0));
            let resp = ui
                .interact(r, ui.id().with(("note", x.track.id)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let over = ui.rect_contains_pointer(r);
            widgets::shadow(ui.painter(), r, 6.0, if over { 20.0 } else { 12.0 }, 70);
            ui.painter().rect_filled(r, 6.0, paper(x.track.id));
            let art = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(36.0, 36.0));
            let tex = x.track.art_url("t67x67").and_then(|u| s.art_tex(&u));
            widgets::art(ui, art, tex, x.track.id, 2.0, false);
            let w = r.right() - art.right() - 20.0 - if over { 22.0 } else { 0.0 };
            let g = one_line(ui, x.track.title(), theme::bold(13.0), INK, w);
            ui.painter()
                .galley(pos2(art.right() + 9.0, art.top() + 1.0), g, INK);
            let g = one_line(ui, x.track.artist(), theme::regular(12.0), SOFT, w);
            ui.painter()
                .galley(pos2(art.right() + 9.0, art.top() + 18.0), g, SOFT);
            let body = Rect::from_min_max(
                pos2(r.left() + 13.0, art.bottom() + 9.0),
                pos2(r.right() - 13.0, r.bottom() - 26.0),
            );
            let g = ui
                .painter()
                .layout(x.text.clone(), theme::regular(13.5), INK, body.width());
            ui.painter().with_clip_rect(body).galley(body.min, g, INK);
            ui.painter().text(
                pos2(r.left() + 13.0, r.bottom() - 10.0),
                Align2::LEFT_BOTTOM,
                when_text(x.at),
                theme::regular(11.0),
                SOFT,
            );
            if over {
                let at = Rect::from_center_size(r.right_top() + vec2(-18.0, 20.0), vec2(26.0, 26.0));
                let b = ui
                    .interact(at, ui.id().with(("note_edit", x.track.id)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t!("Notu düzenle", "Edit the note"));
                icons::paint(ui.painter(), Icon::Pencil, at.shrink(6.5), INK);
                if b.clicked() {
                    return s.edit_note(&x.track);
                }
            }
            let t = x.track.clone();
            resp.context_menu(|ui| s.track_menu(ui, &t, None, acts));
            if resp.on_hover_text(t!("Çal", "Play")).clicked() {
                acts.push(Act::PlayList(vec![x.track], 0));
            }
        });
    }
}
