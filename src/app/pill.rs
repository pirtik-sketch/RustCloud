//! Rust, app/pill.rs, köşe hapı — ekranın kenarında duran, hep üstte küçük oynatıcı: kapak, ad, çalan söz satırı.
//! Windows'un kendi başlık çubuğu yerinde kalır: çerçeveyi çalışırken sökünce eski ekran sürücüleri resmi kaydırıyor.
//! Üstüne gelince düğmeler çıkar; tutup sürükleyince bırakıldığı yere en yakın köşeye yerleşir.

use super::lyricsview::LyrState;
use super::widgets::{self, one_line};
use super::App;
use crate::icons::{self, Icon};
use crate::lyrics;
use crate::theme;
use eframe::egui::{
    self, pos2, vec2, Color32, Frame, Pos2, Rect, Rounding, Sense, Vec2, ViewportCommand, WindowLevel,
};
use std::time::{Duration, Instant};

pub(super) const SIZE: Vec2 = vec2(330.0, 60.0);
const MARGIN: f32 = 14.0;
/// Pencere bu kadar kıpırdamayınca bırakılmış sayılır
const SETTLE: Duration = Duration::from_millis(280);
/// Tekerlekle değişen ses düzeyi bu kadar yazılı kalır
const VOLUME_SHOWN: Duration = Duration::from_millis(1200);

pub(super) struct Pill {
    /// pencerenin son görülen yeri
    seen: Option<Pos2>,
    moved: Option<Instant>,
    volume: Option<Instant>,
}

/// Tam pencereye dönünce geri konacaklar
#[derive(Default, Clone, Copy)]
pub(super) struct Full {
    pub at: Option<Pos2>,
    pub maximized: bool,
}

/// Duruş noktaları: 0–2 üst (sol, orta, sağ), 3–5 alt
fn spot(area: Rect, size: Vec2, k: u8) -> Pos2 {
    let x = match k % 3 {
        0 => area.left() + MARGIN,
        1 => area.center().x - size.x / 2.0,
        _ => area.right() - size.x - MARGIN,
    };
    let y = if k < 3 {
        area.top() + MARGIN
    } else {
        area.bottom() - size.y - MARGIN
    };
    pos2(x, y)
}

fn nearest(area: Rect, size: Vec2, at: Pos2) -> u8 {
    (0..6)
        .min_by(|a, b| {
            let d = |k: u8| spot(area, size, k).distance_sq(at);
            d(*a).total_cmp(&d(*b))
        })
        .unwrap_or(5)
}

impl App {
    pub(super) fn set_pill(&mut self, on: bool) {
        if on == self.pill.is_some() {
            return;
        }
        if !on {
            self.set_mini(false);
            return;
        }
        // başlık çubuğu ve kenarlıkların payı: küçülünce de aynı kalır
        let frame = self.ctx.input(|i| {
            let v = i.viewport();
            let (outer, inner) = (v.outer_rect?, v.inner_rect?);
            Some((outer.size() - inner.size()).max(Vec2::ZERO))
        });
        self.set_mini(true); // tam pencerenin boyunu ve yerini o saklar
        let ctx = self.ctx.clone();
        for c in [
            // boy, pencere biçimi değiştirilmeden sabitlenir
            ViewportCommand::EnableButtons {
                close: true,
                minimized: true,
                maximize: false,
            },
            ViewportCommand::MinInnerSize(SIZE),
            ViewportCommand::MaxInnerSize(SIZE),
            ViewportCommand::InnerSize(SIZE),
            ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop),
        ] {
            ctx.send_viewport_cmd(c);
        }
        if let Some(area) = self.screen_area() {
            let at = spot(area, SIZE + frame.unwrap_or_default(), self.settings.pill_at);
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(at));
        }
        self.pill = Some(Pill {
            seen: None,
            moved: None,
            volume: None,
        });
    }

    /// Pencerenin bulunduğu ekranın görev çubuğu dışındaki alanı (egui noktası)
    pub(super) fn screen_area(&self) -> Option<Rect> {
        let k = self.ctx.pixels_per_point().max(0.1);
        if let Some([l, t, r, b]) = self.desktop.work_area() {
            let px = |v: i32| v as f32 / k;
            return Some(Rect::from_min_max(pos2(px(l), px(t)), pos2(px(r), px(b))));
        }
        let size = self.ctx.input(|i| i.viewport().monitor_size)?;
        Some(Rect::from_min_size(Pos2::ZERO, size))
    }

    /// Sürüklenip bırakıldıysa en yakın duruş noktasına oturt
    fn settle_pill(&mut self) {
        let Some(outer) = self.ctx.input(|i| i.viewport().outer_rect) else {
            return;
        };
        let (at, size) = (outer.min, outer.size());
        let down = self.ctx.input(|i| i.pointer.any_down());
        let Some(pill) = &mut self.pill else { return };
        if pill.seen.map_or(true, |s| s.distance(at) > 1.0) {
            // ilk görülüşte de yerini denetle: pencere yöneticisi başka yere koymuş olabilir
            pill.seen = Some(at);
            pill.moved = Some(Instant::now());
        }
        let Some(when) = pill.moved else { return };
        if down || when.elapsed() < SETTLE {
            self.ctx.request_repaint_after(SETTLE);
            return;
        }
        pill.moved = None;
        let Some(area) = self.screen_area() else { return };
        let k = nearest(area, size, at);
        let to = spot(area, size, k);
        if to.distance(at) > 2.0 {
            self.ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to));
        }
        if self.settings.pill_at != k {
            self.settings.pill_at = k;
            self.save_settings();
        }
    }

    /// Şu an söylenen satır (zamanlı söz varsa)
    fn lyric_now(&self) -> Option<&str> {
        let LyrState::Ready(s) = &self.lyr.state else {
            return None;
        };
        let l = s.lyrics.as_ref().filter(|l| l.synced)?;
        if self.lyr.id != self.current_id() {
            return None;
        }
        let ms = s.lyric_ms(self.pos_ms());
        let i = lyrics::current_line(&l.lines, ms)?;
        let line = &l.lines[i];
        // satır söylenip bitti, sıradaki uzakta: eski söz asılı kalmasın
        let old = ms > lyrics::line_end(&l.lines, i) + 4000;
        (!line.text.is_empty() && !old).then_some(line.text.as_str())
    }

    pub(super) fn pill_view(&mut self, ctx: &egui::Context) {
        self.settle_pill();
        if self.settings.pill_lyrics && self.is_playing() {
            self.ensure_lyrics();
        }
        let p = theme::p();
        let t = self.current().cloned();
        let tex = t
            .as_ref()
            .and_then(|t| t.art_url("t300x300"))
            .and_then(|u| self.art_tex(&u));
        egui::CentralPanel::default()
            .frame(Frame::none().fill(theme::film(p.bg, 70)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let back = ui.interact(full, ui.id().with("pill"), Sense::click_and_drag());
                if back.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if back.double_clicked() {
                    self.set_pill(false);
                }
                let hov = ui.rect_contains_pointer(full);
                let wheel = ui.input(|i| i.raw_scroll_delta.y);
                if hov && wheel != 0.0 {
                    let v = self.volume + 0.05 * wheel.signum();
                    self.set_volume(v);
                    self.save_settings();
                    if let Some(x) = &mut self.pill {
                        x.volume = Some(Instant::now());
                    }
                }
                // kapak: üstüne gelince oynat/duraklat
                let art = Rect::from_min_size(full.min + vec2(8.0, 8.0), vec2(44.0, 44.0));
                widgets::art(ui, art, tex, t.as_ref().map_or(0, |t| t.id), 10.0, false);
                let ar = ui
                    .interact(art, ui.id().with("pill_art"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if hov {
                    let rad = Rounding::same(widgets::art_radius(art, 10.0));
                    ui.painter().rect_filled(art, rad, Color32::from_black_alpha(120));
                    let icon = if self.is_playing() {
                        Icon::Pause
                    } else {
                        Icon::Play
                    };
                    icons::paint(
                        ui.painter(),
                        icon,
                        Rect::from_center_size(art.center(), vec2(14.0, 15.0)),
                        Color32::WHITE,
                    );
                }
                if ar.clicked() {
                    self.toggle();
                }
                // sağ: düğmeler ya da çalıyor çubukları
                let mut right = full.right() - 12.0;
                if hov {
                    right = self.pill_buttons(ui, full, t.as_ref());
                } else if self.is_playing() {
                    let r = Rect::from_center_size(pos2(right - 8.0, full.center().y), vec2(15.0, 15.0));
                    let time = ui.input(|i| i.time);
                    widgets::eq_bars(ui.painter(), r, time, p.accent, true);
                    right -= 24.0;
                }
                self.pill_text(
                    ui,
                    Rect::from_min_max(pos2(art.right() + 11.0, full.top()), pos2(right, full.bottom())),
                );
                // ilerleme
                let dur = t.as_ref().map_or(0, |t| t.duration_ms()).max(1);
                let f = (self.pos_ms() as f32 / dur as f32).clamp(0.0, 1.0);
                let y = full.bottom() - 2.5;
                ui.painter().rect_filled(
                    Rect::from_min_max(
                        pos2(full.left(), y),
                        pos2(full.left() + full.width() * f, full.bottom()),
                    ),
                    0.0,
                    p.accent,
                );
            });
        if self.is_playing() {
            ctx.request_repaint_after(Duration::from_millis(66));
        }
    }

    /// Üstte ad, altta söz satırı / bildirim / ses düzeyi / sanatçı
    fn pill_text(&self, ui: &egui::Ui, r: Rect) {
        let p = theme::p();
        let title = self
            .current()
            .map_or(t!("Çalan bir şey yok", "Nothing playing"), |t| t.title());
        let g = one_line(ui, title, theme::bold(13.5), p.text, r.width());
        ui.painter()
            .galley(pos2(r.left(), r.center().y - 18.0), g, p.text);
        let shown = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() < VOLUME_SHOWN);
        let volume = self.pill.as_ref().is_some_and(|x| shown(x.volume));
        let (text, color) = if volume {
            let v = (self.volume * 100.0).round();
            (tf!("Ses %{}", "Volume {}%", v), p.accent)
        } else if let Some(n) = self.notice.as_ref().filter(|n| n.at.elapsed().as_secs() < 3) {
            (n.msg.clone(), p.accent)
        } else if let Some(l) = self.lyric_now().filter(|_| self.settings.pill_lyrics) {
            (l.to_owned(), p.text)
        } else if let Some(c) = self.chapter_now() {
            (c.to_owned(), p.secondary)
        } else {
            (self.current().map_or("", |t| t.artist()).to_owned(), p.secondary)
        };
        let g = one_line(ui, &text, theme::regular(12.5), color, r.width());
        ui.painter().galley(pos2(r.left(), r.center().y + 1.0), g, color);
    }

    /// Üstüne gelince çıkan düğmeler; soldaki ilk düğmenin sol kenarını döndürür
    fn pill_buttons(&mut self, ui: &mut egui::Ui, full: Rect, t: Option<&crate::sc::Track>) -> f32 {
        let p = theme::p();
        let step = 26.0;
        let slot = |k: usize| {
            let x = full.right() - 20.0 - k as f32 * step;
            Rect::from_center_size(pos2(x, full.center().y), vec2(26.0, 26.0))
        };
        let hit = |ui: &mut egui::Ui, k: usize, icon: Icon, on: bool, tip: &str| {
            let c = if on { p.accent } else { p.text };
            widgets::hit_icon(ui, slot(k), ui.id().with(("pill_b", k)), icon, c, p.accent)
                .on_hover_text(tip)
                .clicked()
        };
        if hit(
            ui,
            0,
            Icon::Expand,
            false,
            t!("Tam pencere (Ctrl+M)", "Full window (Ctrl+M)"),
        ) {
            self.set_pill(false);
        }
        if hit(ui, 1, Icon::Next, false, t!("Sonraki", "Next")) {
            self.next(false);
        }
        if hit(ui, 2, Icon::Prev, false, t!("Önceki", "Previous")) {
            self.prev();
        }
        let Some(t) = t else { return slot(2).left() };
        let liked = self.is_liked(t.id);
        let heart = if liked { Icon::Heart } else { Icon::HeartLine };
        if hit(ui, 3, heart, liked, t!("Beğen", "Like")) {
            self.toggle_like(t);
        }
        let has = self.in_lists.contains(&t.id);
        let plus = if has { Icon::Check } else { Icon::Plus };
        // listelerdeki parçada seçici açılırdı, hapa sığmaz
        if hit(ui, 4, plus, has, t!("Listeme ekle", "Add to my list")) && !has {
            self.quick_add(t.clone());
        }
        slot(4).left()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_the_closest_corner() {
        // ikinci ekranın görev çubuğu dışındaki alanı
        let area = Rect::from_min_max(pos2(1920.0, 0.0), pos2(3840.0, 1040.0));
        for k in 0..6 {
            let at = spot(area, SIZE, k);
            assert!(area.contains(at) && area.contains(at + SIZE), "{k}");
            assert_eq!(nearest(area, SIZE, at + vec2(60.0, -40.0)), k);
        }
        assert_eq!(nearest(area, SIZE, pos2(5000.0, 5000.0)), 5);
        assert_eq!(nearest(area, SIZE, pos2(0.0, 0.0)), 0);
    }
}
