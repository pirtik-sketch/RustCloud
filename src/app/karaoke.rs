//! Rust, app/karaoke.rs, karaoke — bütün ekranı kaplayan sözler, vokal kısma, boşluklarda geri sayım noktaları.
//! Çıkınca vokal ayarı, tam ekran ve açık sekme eski haline döner.

use super::lyricsview::{offset_chips, sweep, under_alpha, LyrState};
use super::now::NowTab;
use super::widgets::{self, one_line};
use super::App;
use crate::icons::{self, Icon};
use crate::lyrics::{self, Line, Lyrics, Stored};
use crate::sc::Track;
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Frame, Layout, Rect, RichText, Sense};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Düğmeler imleç durunca bu kadar sonra kaybolur
const CONTROLS: Duration = Duration::from_millis(2600);
/// Söylenecek satıra bu kadardan fazla varsa geri sayım gösterilir
const GAP: i64 = 3500;

pub(super) struct Karaoke {
    /// vokalin ne kadarı kısılıyor, 0..1
    pub cut: f32,
    scroll: Option<f32>,
    moved: Instant,
    // açılmadan önceki hal
    was_open: bool,
    was_tab: NowTab,
    was_full: bool,
}

/// Ekranın ortasında duracak satır ve boşluktaysak ona kalan süre (ms)
fn focus(lines: &[Line], ms: i64) -> (usize, Option<i64>) {
    let sung = |i: usize| lines[i].text.is_empty() || lyrics::line_progress(lines, i, ms) >= 1.0;
    let next = |from: usize| (from..lines.len()).find(|i| !lines[*i].text.is_empty());
    let wait = |i: usize| lines[i].ms as i64 - ms;
    match lyrics::current_line(lines, ms) {
        None => match next(0) {
            Some(n) => (n, Some(wait(n)).filter(|w| *w > 300)),
            None => (0, None),
        },
        Some(i) if sung(i) => match next(i + 1) {
            // kısa aralarda satır yerinde kalsın, gözü yormasın
            Some(n) if lines[i].text.is_empty() || lines[n].ms as i64 - lyrics::line_end(lines, i) >= GAP => {
                (n, Some(wait(n)))
            }
            _ => (i, None),
        },
        Some(i) => (i, None),
    }
}

impl App {
    pub(super) fn open_karaoke(&mut self) {
        if self.karaoke.is_some() {
            return;
        }
        if self.current().is_none() {
            self.notify(
                t!(
                    "Önce bir şarkı aç, sonra birlikte söyleyelim",
                    "Play a song first, then let's sing"
                ),
                false,
            );
            return;
        }
        if self.mini {
            self.set_mini(false);
        }
        self.karaoke = Some(Karaoke {
            cut: self.settings.karaoke_cut,
            scroll: None,
            moved: Instant::now(),
            was_open: self.now.open,
            was_tab: self.now.tab,
            was_full: self.now.fullscreen,
        });
        self.sound = None;
        self.queue_open = false;
        self.now.open = true;
        self.now.tab = NowTab::Lyrics;
        self.set_fullscreen(true);
        self.apply_fx();
    }

    pub(super) fn close_karaoke(&mut self) {
        let Some(k) = self.karaoke.take() else { return };
        self.settings.karaoke_cut = k.cut;
        self.save_settings();
        self.apply_fx();
        self.now.open = k.was_open;
        self.now.tab = k.was_tab;
        self.set_fullscreen(k.was_full);
    }

    pub(super) fn karaoke_view(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        self.ensure_lyrics();
        let mut close = false;
        egui::CentralPanel::default()
            .frame(Frame::none().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed()) {
                    if let Some(k) = &mut self.karaoke {
                        k.moved = Instant::now();
                    }
                }
                let show = self
                    .karaoke
                    .as_ref()
                    .is_some_and(|k| k.moved.elapsed() < CONTROLS);
                let a = ui.ctx().animate_bool_with_time(
                    egui::Id::new("kara_tools"),
                    show || !self.is_playing(),
                    0.25,
                );
                if self.is_playing() {
                    let bands = self.viz_bands.clone();
                    widgets::draw_spectrum(
                        ui.painter(),
                        Rect::from_min_max(pos2(full.left(), full.bottom() - full.height() * 0.2), full.max),
                        &bands,
                        theme::fade(p.text, 0.06),
                        8.0,
                    );
                }
                let Some(t) = self.current().cloned() else {
                    close = true;
                    return;
                };
                let body = Rect::from_min_max(
                    full.min + vec2(0.0, 72.0),
                    pos2(full.right(), full.bottom() - 72.0),
                );
                let ready = match &self.lyr.state {
                    LyrState::Ready(s) => s
                        .lyrics
                        .clone()
                        .filter(|l| l.synced && !l.instrumental)
                        .map(|l| (s.clone(), l)),
                    _ => None,
                };
                match ready {
                    Some((s, l)) => self.karaoke_lines(ui, body, &s, &l),
                    None => {
                        // zamanlı söz yok: elle arama ve düz sözler aynı ekranda
                        let w = body.width().min(820.0);
                        let area = Rect::from_center_size(body.center(), vec2(w, body.height()));
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(area)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        self.lyrics_view(&mut child, &t);
                    }
                }
                self.karaoke_title(ui, full, &t, a);
                if a > 0.01 {
                    close |= self.karaoke_tools(ui, full, &t, a);
                } else {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::None);
                }
            });
        if close {
            self.close_karaoke();
        } else if self.is_playing() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    /// Sol üstte küçük kapak, ad; sağda kapat
    pub(super) fn karaoke_title(&mut self, ui: &mut egui::Ui, full: Rect, t: &Track, a: f32) {
        let p = theme::p();
        let art = Rect::from_min_size(full.min + vec2(24.0, 18.0), vec2(42.0, 42.0));
        let tex = t.art_url("t300x300").and_then(|u| self.art_tex(&u));
        widgets::art(ui, art, tex, t.id, 8.0, false);
        let k = 0.55 + 0.45 * a;
        let (c1, c2) = (theme::fade(p.text, k), theme::fade(p.secondary, k));
        let w = (full.width() * 0.5).max(120.0);
        let g = one_line(ui, t.title(), theme::bold(15.0), c1, w);
        ui.painter()
            .galley(pos2(art.right() + 12.0, art.top() + 2.0), g, c1);
        let g = one_line(ui, t.artist(), theme::regular(13.0), c2, w);
        ui.painter()
            .galley(pos2(art.right() + 12.0, art.top() + 23.0), g, c2);
    }

    /// Alttaki kumanda; "kapat"a basıldıysa true
    fn karaoke_tools(&mut self, ui: &mut egui::Ui, full: Rect, t: &Track, a: f32) -> bool {
        let p = theme::p();
        let mut close = false;
        let x = Rect::from_center_size(pos2(full.right() - 40.0, full.top() + 38.0), vec2(36.0, 36.0));
        ui.painter()
            .circle_filled(x.center(), 18.0, theme::fade(p.text, 0.12 * a));
        if widgets::hit_icon(
            ui,
            x.shrink(4.0),
            ui.id().with("kara_close"),
            Icon::Close,
            theme::fade(p.text, a),
            p.accent,
        )
        .on_hover_text(t!("Karaokeden çık (Esc)", "Leave karaoke (Esc)"))
        .clicked()
        {
            close = true;
        }
        let w = (full.width() - 80.0).min(980.0);
        let r = Rect::from_min_size(
            pos2(full.center().x - w / 2.0, full.bottom() - 98.0 + (1.0 - a) * 14.0),
            vec2(w, 86.0),
        );
        ui.painter().rect_filled(r, 22.0, theme::fade(p.popup, 0.82 * a));
        if a < 0.6 {
            return close; // solarken tıklanmasın
        }
        let line = Rect::from_min_size(r.min + vec2(14.0, 6.0), vec2(r.width() - 28.0, 32.0));
        self.timeline(ui, line, "kara_line", 22.0);
        let row = Rect::from_min_max(
            pos2(r.left() + 18.0, line.bottom() + 2.0),
            r.max - vec2(18.0, 8.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let ui = &mut child;
        ui.spacing_mut().item_spacing.x = 6.0;
        if icons::button(ui, Icon::Prev, 30.0, false).clicked() {
            self.prev();
        }
        let play = if self.is_playing() {
            Icon::Pause
        } else {
            Icon::Play
        };
        if icons::round_button(ui, play, 36.0, p.accent, p.on_accent).clicked() {
            self.toggle();
        }
        if icons::button(ui, Icon::Next, 30.0, false).clicked() {
            self.next(false);
        }
        ui.add_space(14.0);
        // kaydırıcı vokalin kalan kısmını gösterir: sola çektikçe kısılır
        let tip = t!(
            "Ortadaki sesi kısar; bazı kayıtlarda vokal tamamen kaybolmaz",
            "Turns down what's in the centre; some recordings keep a bit of the vocals"
        );
        let (ir, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        icons::paint(ui.painter(), Icon::Mic, ir, p.text);
        ui.label(RichText::new(t!("Vokal", "Vocals")).size(13.0).color(p.text))
            .on_hover_text(tip);
        let mut left = self.karaoke.as_ref().map_or(1.0, |k| 1.0 - k.cut) * 100.0;
        ui.spacing_mut().slider_width = 130.0;
        ui.spacing_mut().interact_size.y = 28.0;
        let s = ui.add(
            egui::Slider::new(&mut left, 0.0..=100.0)
                .fixed_decimals(0)
                .suffix("%"),
        );
        if s.on_hover_text(tip).changed() {
            if let Some(k) = &mut self.karaoke {
                k.cut = 1.0 - left / 100.0;
            }
            self.apply_fx();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for (label, d) in [("A+", 2.0f32), ("A−", -2.0)] {
                if widgets::chip(ui, label, false).clicked() {
                    self.settings.lyrics_size = (self.settings.lyrics_size + d).clamp(16.0, 48.0);
                    self.save_settings();
                }
            }
            ui.add_space(8.0);
            let changed = match &self.lyr.state {
                LyrState::Ready(s) if s.lyrics.is_some() => offset_chips(ui, t.id, s),
                _ => None,
            };
            if let Some(s) = changed {
                self.lyr.state = LyrState::Ready(s);
            }
            ui.add_space(8.0);
            self.translate_chip(ui);
        });
        close
    }

    /// Büyük, ortalı satırlar: söylenen satır dolarak ilerler, sıradaki altta bekler
    fn karaoke_lines(&mut self, ui: &mut egui::Ui, area: Rect, s: &Stored, l: &Lyrics) {
        let p = theme::p();
        let k = (self.settings.lyrics_size / 26.0).clamp(0.65, 1.6);
        let size = (area.height() * 0.088).min(area.width() * 0.05).clamp(24.0, 92.0) * k;
        let gap = size * 0.8;
        let w = area.width() * 0.88;
        let ms = s.lyric_ms(self.pos_ms());
        let (at, wait) = focus(&l.lines, ms);
        let under = self.under_lines(s, l);
        let centred = |text: &str, font| {
            let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, p.text, w);
            job.halign = Align::Center;
            ui.fonts(|f| f.layout_job(job))
        };
        let mut y = 0.0;
        type Row = (f32, Arc<egui::Galley>, Vec<(Arc<egui::Galley>, bool)>);
        let rows: Vec<Option<Row>> = l
            .lines
            .iter()
            .enumerate()
            .map(|(i, x)| {
                if x.text.is_empty() {
                    return None;
                }
                let g = centred(&x.text, theme::bold(size));
                let low: Vec<_> = under
                    .of(i)
                    .map(|(t, tr)| (centred(t, theme::regular(size * 0.48)), tr))
                    .collect();
                let top = y;
                y += g.size().y + low.iter().map(|(u, _)| u.size().y).sum::<f32>() + gap;
                Some((top, g, low))
            })
            .collect();
        let Some(Some((top, g, _))) = rows.get(at) else {
            return;
        };
        let target = top + g.size().y / 2.0;
        let Some(state) = &mut self.karaoke else { return };
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let now = state.scroll.unwrap_or(target);
        let d = target - now;
        // uzağa sarınca hemen, yakına yumuşak
        let scroll = if d.abs() > area.height() * 1.2 {
            target
        } else {
            now + d * (1.0 - (-dt * 7.5).exp())
        };
        state.scroll = Some(scroll);
        if d.abs() > 0.5 {
            ui.ctx().request_repaint();
        }
        let pt = ui.painter().with_clip_rect(area);
        let middle = area.top() + area.height() * 0.44;
        let mut seek = None;
        for (i, row) in rows.iter().enumerate() {
            let Some((top, g, low)) = row else { continue };
            let c = pos2(area.center().x, middle + top - scroll);
            if c.y > area.bottom() + 20.0 || c.y + g.size().y < area.top() - 20.0 {
                continue;
            }
            // ortadan uzaklaştıkça sönsün, kenarda kesik görünmesin
            let mid = c.y + g.size().y / 2.0;
            let off = ((mid - middle) / (area.height() * 0.5)).abs();
            let room = (c.y - area.top()).min(area.bottom() - c.y - g.size().y);
            let edge = (room / 46.0 + 0.4).clamp(0.0, 1.0);
            let dim = if i == at {
                0.42
            } else {
                (0.36 - 0.26 * off).max(0.08) * edge
            };
            pt.galley_with_override_text_color(c, g.clone(), theme::fade(p.text, dim));
            let mut below = c + vec2(0.0, g.size().y);
            for (u, tr) in low {
                let k = under_alpha(*tr, i == at, dim);
                pt.galley_with_override_text_color(below, u.clone(), theme::fade(p.text, k));
                below.y += u.size().y;
            }
            let hit = g.rect.translate(c.to_vec2()).expand2(vec2(14.0, gap * 0.3));
            if i == at && wait.is_none() {
                sweep(
                    ui,
                    Rect::from_min_size(c, g.size()),
                    g,
                    lyrics::line_progress(&l.lines, i, ms),
                    p.text,
                );
            }
            let r = ui.interact(hit.intersect(area), ui.id().with(("kara", i)), Sense::click());
            if r.clicked() {
                seek = Some(l.lines[i].ms);
            }
        }
        if let Some(wait) = wait {
            countdown(
                &pt,
                pos2(area.center().x, middle + top - scroll - gap * 0.55),
                size,
                wait,
            );
        }
        if let Some(ms) = seek {
            self.seek_ms(s.track_ms(ms));
        }
    }
}

/// Söylemeye üç saniye kala birer birer yanan üç nokta; daha uzunsa kalan süre de yazar
fn countdown(pt: &egui::Painter, c: egui::Pos2, size: f32, wait: i64) {
    let p = theme::p();
    let r = (size * 0.12).clamp(5.0, 11.0);
    for k in 0..3 {
        let on = ((3000 - wait) as f32 / 1000.0 - k as f32).clamp(0.0, 1.0);
        let x = c.x + (k as f32 - 1.0) * r * 3.6;
        pt.circle_filled(
            pos2(x, c.y),
            r * (0.8 + 0.35 * on),
            theme::fade(p.text, 0.25 + 0.75 * on),
        );
    }
    if wait > 8000 {
        pt.text(
            pos2(c.x + r * 9.0, c.y),
            Align2::LEFT_CENTER,
            fmt_time(wait as u64),
            theme::regular((size * 0.3).max(13.0)),
            p.secondary,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::parse_lrc;

    #[test]
    fn next_line_comes_to_the_middle_in_gaps() {
        let l = parse_lrc("[00:05.00]bir iki üç\n[00:08.00]dört\n[00:10.00]\n[00:30.00]beş");
        // başlamadan önce ilk satıra geri sayım
        assert_eq!(focus(&l, 0), (0, Some(5000)));
        assert_eq!(focus(&l, 5200), (0, None));
        // kısa arada satır yerinde kalır
        assert_eq!(focus(&l, 7900), (0, None));
        assert_eq!(focus(&l, 8100), (1, None));
        // boş satır: enstrümantal, sıradaki satıra 18 sn
        assert_eq!(focus(&l, 12_000), (3, Some(18_000)));
        assert_eq!(focus(&l, 99_000), (3, None));
        assert_eq!(focus(&[], 10), (0, None));
        // boş satır konmamış uzun ara da sayılır
        let l = parse_lrc("[00:01.00]kısa\n[00:20.00]son");
        assert_eq!(focus(&l, 1300), (0, None));
        assert_eq!(focus(&l, 4000), (1, Some(16_000)));
    }
}
