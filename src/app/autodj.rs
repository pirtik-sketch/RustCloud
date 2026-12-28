//! Rust, app/autodj.rs, otomatik DJ'nin arayüzü — "Sıradaki" listesinin üstündeki satır (aç/kapa, sıradaki geçiş,
//! geçişi dinle) ve dalga formundaki geçiş işareti. Planı dj.rs yapar, geçişi player.rs çalar.

use super::widgets::{self, one_line};
use super::App;
use crate::dj::Mix;
use crate::icons::{self, Icon};
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Rect, Sense, Stroke};

/// "Dinle" geçişin bu kadar öncesine atlar (sn)
const LISTEN: f64 = 6.0;

/// "126 → 123 BPM" ya da neden vuruşların eşlenmediği
fn describe(m: &Mix) -> String {
    let (a, b) = (m.bpm.0.round(), m.bpm.1.round());
    match m.beat {
        Some(_) => format!("{a} → {b} BPM"),
        None if a > 0.0 && b > 0.0 => tf!(
            "{} ve {} BPM: tempolar uzak, yumuşak geçiş",
            "{} and {} BPM: too far apart, soft fade",
            a,
            b
        ),
        None => t!("belirgin ritim yok, yumuşak geçiş", "no clear beat, soft fade").into(),
    }
}

impl App {
    /// Çalan parçadan sıradakine planlanan geçiş
    pub(super) fn dj_mix(&self) -> Option<Mix> {
        let live = self.settings.auto_dj && !self.loading && self.pstat.gen == self.gen;
        self.pstat.mix.filter(|_| live)
    }

    pub(super) fn set_auto_dj(&mut self, on: bool) {
        self.settings.auto_dj = on;
        self.save_settings();
        // hazırlanmış sıradaki yeni ayarla baştan hazırlansın
        self.plan_reset = true;
    }

    /// Listenin üstündeki satır
    pub(super) fn dj_row(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let on = self.settings.auto_dj;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        ui.painter().rect_filled(r, theme::r(4.0, 12.0), p.card);
        let tint = if on { p.accent } else { p.secondary };
        let icon = Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), vec2(20.0, 20.0));
        icons::paint(ui.painter(), Icon::Dj, icon, tint);

        let mut flip = on;
        let sw = Rect::from_center_size(pos2(r.right() - 34.0, r.center().y), vec2(44.0, 24.0));
        let mut side = ui.new_child(egui::UiBuilder::new().max_rect(sw));
        if widgets::toggle(&mut side, &mut flip).changed() {
            self.set_auto_dj(flip);
        }
        let mut right = sw.left() - 12.0;
        let mix = self.dj_mix();
        // geçişe daha varsa yakınına atlayıp dinleme düğmesi
        let ahead = mix.filter(|m| m.out_at - LISTEN > self.pos_ms() as f64 / 1000.0 + 2.0);
        if let Some(m) = ahead {
            let text = t!("Dinle", "Listen");
            let g = ui
                .painter()
                .layout_no_wrap(text.into(), theme::bold(12.5), p.accent);
            let b = Rect::from_center_size(
                pos2(right - g.size().x / 2.0 - 10.0, r.center().y),
                g.size() + vec2(20.0, 12.0),
            );
            let resp = ui
                .interact(b, ui.id().with("dj_listen"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("Geçişin hemen öncesine atla", "Jump to just before the mix"));
            let line = if resp.hovered() { 1.0 } else { 0.5 };
            ui.painter().rect_stroke(
                b,
                theme::r(4.0, 13.0),
                Stroke::new(1.0_f32, theme::fade(p.accent, line)),
            );
            ui.painter().galley(b.center() - g.size() / 2.0, g, p.accent);
            if resp.clicked() {
                self.seek_ms(((m.out_at - LISTEN).max(0.0) * 1000.0) as u64);
                if self.pstat.paused {
                    self.toggle();
                }
            }
            right = b.left() - 10.0;
        }

        let sub = if !on {
            t!(
                "Şarkıları vuruşundan birbirine bağlar",
                "Blends songs together on the beat"
            )
            .to_owned()
        } else if self.pstat.mixing {
            t!("Geçiş sürüyor…", "Mixing now…").to_owned()
        } else if let Some(m) = &mix {
            format!("{} · {}", fmt_time((m.out_at * 1000.0) as u64), describe(m))
        } else {
            t!(
                "Geçiş, parçanın sonuna doğru hazırlanır",
                "The mix is prepared near the end of the track"
            )
            .to_owned()
        };
        let x = icon.right() + 14.0;
        let title = t!("Otomatik DJ", "Auto DJ");
        let g = one_line(ui, title, theme::bold(13.5), p.text, right - x);
        ui.painter().galley(pos2(x, r.top() + 6.0), g, p.text);
        let g = one_line(ui, &sub, theme::regular(12.0), p.secondary, right - x);
        let cut = g.elided;
        ui.painter().galley(pos2(x, r.top() + 25.0), g, p.secondary);
        if cut {
            let area = Rect::from_min_max(pos2(x, r.top()), pos2(right, r.bottom()));
            ui.interact(area, ui.id().with("dj_text"), Sense::hover())
                .on_hover_text(sub);
        }
        ui.add_space(6.0);
    }

    /// Dalga formunda geçişin yeri: kısılan ve açılan iki çizgi
    pub(super) fn dj_mark(&self, pt: &egui::Painter, bar: Rect, dur: u64) {
        let Some(m) = self.dj_mix().filter(|_| dur > 0) else {
            return;
        };
        let p = theme::p();
        let at = |t: f64| bar.left() + (t * 1000.0 / dur as f64).clamp(0.0, 1.0) as f32 * bar.width();
        let (a, b) = (at(m.out_at), at(m.out_at + m.len));
        let r = Rect::from_min_max(pos2(a, bar.top()), pos2(b.max(a + 9.0), bar.bottom()));
        pt.rect_filled(r, 2.0, theme::fade(p.accent, 0.16));
        let s = Stroke::new(1.2_f32, theme::fade(p.accent, 0.8));
        pt.line_segment([r.left_top(), r.right_bottom()], s);
        pt.line_segment([r.left_bottom(), r.right_top()], s);
    }

    /// Dalga formunda imleç geçişin üstündeyse ipucuna eklenecek yazı
    pub(super) fn dj_tip(&self, ms: u64) -> Option<String> {
        let m = self.dj_mix()?;
        let t = ms as f64 / 1000.0;
        (m.out_at - 1.0..m.out_at + m.len + 1.0)
            .contains(&t)
            .then(|| tf!("otomatik DJ, {}", "auto DJ, {}", describe(&m)))
    }
}
