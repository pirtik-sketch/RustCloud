//! Rust, app/statspage.rs, "İstatistiklerin" — dinleme süresi, en çok dinlenen sanatçılar/parçalar,
//! son 30 gün ve saatlere göre dağılım. Veriler yalnızca bu bilgisayarda (plays.jsonl).

use super::card::hours_text;
use super::pages::Act;
use super::widgets::{self, one_line};
use super::App;
use crate::sc::{Entry, EntryKind};
use crate::theme;
use crate::util::{civil, thousands};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense};

impl App {
    pub(super) fn stats_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let s = self.stats_summary();
        let sa = self.page_scroll("stats");
        let mut recap = false;
        let out = sa.show(ui, |ui| {
            ui.add_space(24.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t!("İstatistiklerin", "Your stats"))
                        .font(theme::bold(26.0))
                        .color(p.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.stats_clear_armed {
                        t!("Emin misin? Tekrar bas", "Sure? Press again")
                    } else {
                        t!("Kaydı sil", "Delete history")
                    };
                    if widgets::pill(ui, label, self.stats_clear_armed)
                        .on_hover_text(t!(
                            "Tüm dinleme kaydını siler; geri alınamaz",
                            "Deletes the whole listening log; can't be undone"
                        ))
                        .clicked()
                    {
                        if self.stats_clear_armed {
                            crate::stats::clear();
                            self.stats_view = None;
                            self.stats_clear_armed = false;
                            self.notify(t!("Dinleme kaydı silindi", "Listening log deleted"), false);
                        } else {
                            self.stats_clear_armed = true;
                        }
                    }
                    if widgets::accent_button(ui, t!("Yılın özeti", "Year in review")).clicked() {
                        recap = true;
                    }
                    for (k, name) in [
                        (3u8, t!("Tüm zamanlar", "All time")),
                        (2, t!("Bu yıl", "Past year")),
                        (1, t!("30 gün", "30 days")),
                        (0, t!("7 gün", "7 days")),
                    ] {
                        if widgets::pill(ui, name, self.stats_period == k).clicked() {
                            self.stats_period = k;
                        }
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!(
                    "30 sn'den uzun dinlemeler sayılır; kayıt yalnızca bu bilgisayarda tutulur.",
                    "Listens over 30 s count; the log stays on this computer."
                ))
                .size(13.0)
                .color(p.secondary),
            );
            ui.add_space(20.0);

            // büyük sayılar
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
            let cw = (row.width() - 32.0) / 3.0;
            for (k, (label, value)) in [
                (t!("Dinleme süresi", "Listening time"), hours_text(s.total_ms)),
                (t!("Dinleme", "Plays"), s.plays.to_string()),
                (t!("Farklı sanatçı", "Artists"), s.artists.len().to_string()),
            ]
            .into_iter()
            .enumerate()
            {
                let r = Rect::from_min_size(
                    pos2(row.left() + k as f32 * (cw + 16.0), row.top()),
                    vec2(cw, row.height()),
                );
                let col = if k == 0 {
                    theme::darken(p.accent, if p.dark { 0.45 } else { 0.9 })
                } else {
                    p.card
                };
                ui.painter().rect_filled(r, 6.0, col);
                ui.painter().text(
                    r.min + vec2(18.0, 16.0),
                    Align2::LEFT_TOP,
                    label,
                    theme::bold(13.0),
                    if k == 0 { Color32::WHITE } else { p.secondary },
                );
                ui.painter().text(
                    r.min + vec2(18.0, 40.0),
                    Align2::LEFT_TOP,
                    value,
                    theme::bold(30.0),
                    if k == 0 { Color32::WHITE } else { p.text },
                );
            }
            ui.add_space(28.0);
            if s.year.iter().any(|m| *m > 0) {
                heatmap(ui, &s.year);
                ui.add_space(28.0);
            }
            if s.plays == 0 {
                ui.label(
                    RichText::new(t!(
                        "Bu aralıkta henüz kayıt yok. Biraz müzik dinle, burası dolsun.",
                        "Nothing logged in this range yet. Play some music and come back."
                    ))
                    .size(15.0)
                    .color(p.secondary),
                );
                return;
            }
            let s2 = s.clone();
            self.columns(
                ui,
                acts,
                |me, ui, acts| me.stats_main(ui, &s2, acts),
                |me, ui, _| me.stats_side(ui, &s2),
            );
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
        if recap {
            self.open_recap(None);
        }
    }

    fn stats_main(&mut self, ui: &mut egui::Ui, s: &crate::stats::Summary, acts: &mut Vec<Act>) {
        let p = theme::p();
        self.section_head(ui, t!("En çok dinlediğin sanatçılar", "Top artists"), None);
        let max = s.artists.first().map_or(1, |a| a.ms.max(1));
        for (i, a) in s.artists.iter().take(10).enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, 4.0, p.surface);
            }
            ui.painter().text(
                pos2(r.left() + 16.0, r.center().y),
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                theme::bold(15.0),
                p.secondary,
            );
            let av = Rect::from_min_size(pos2(r.left() + 36.0, r.center().y - 21.0), vec2(42.0, 42.0));
            let tex = a.art.as_deref().and_then(|u| self.art_tex(u));
            widgets::art(ui, av, tex, i as u64 + 31, 0.0, true);
            let x = av.right() + 14.0;
            let w = r.right() - x - 110.0;
            ui.painter().galley(
                pos2(x, r.top() + 9.0),
                one_line(ui, &a.name, theme::bold(14.0), p.text, w),
                p.text,
            );
            let bar = Rect::from_min_size(pos2(x, r.top() + 34.0), vec2(w * a.ms as f32 / max as f32, 6.0));
            ui.painter().rect_filled(bar, 3.0, p.accent);
            ui.painter().text(
                pos2(r.right() - 8.0, r.center().y),
                Align2::RIGHT_CENTER,
                hours_text(a.ms),
                theme::regular(13.0),
                p.secondary,
            );
            if let Some(id) = a.id {
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    acts.push(Act::OpenEntry(Entry {
                        kind: EntryKind::User(id),
                        title: a.name.clone(),
                        subtitle: String::new(),
                        art_url: None,
                        url: None,
                    }));
                }
            }
        }
        ui.add_space(26.0);
        self.section_head(ui, t!("En çok dinlediğin parçalar", "Top tracks"), None);
        for (i, t) in s.tracks.iter().take(15).enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, 4.0, p.surface);
            }
            ui.painter().text(
                pos2(r.left() + 16.0, r.center().y),
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                theme::bold(15.0),
                p.secondary,
            );
            let art = Rect::from_min_size(pos2(r.left() + 36.0, r.center().y - 20.0), vec2(40.0, 40.0));
            let tex = t.art.as_deref().and_then(|u| self.art_tex(u));
            widgets::art(ui, art, tex, t.id, 0.0, false);
            if resp.hovered() {
                ui.painter().rect_filled(art, 0.0, Color32::from_black_alpha(110));
                crate::icons::paint(
                    ui.painter(),
                    crate::icons::Icon::Play,
                    art.shrink(12.0),
                    Color32::WHITE,
                );
            }
            let x = art.right() + 14.0;
            let w = r.right() - x - 120.0;
            ui.painter().galley(
                pos2(x, r.top() + 8.0),
                one_line(ui, &t.title, theme::bold(14.0), p.text, w),
                p.text,
            );
            ui.painter().galley(
                pos2(x, r.top() + 27.0),
                one_line(ui, &t.artist, theme::regular(12.0), p.secondary, w),
                p.secondary,
            );
            ui.painter().text(
                pos2(r.right() - 8.0, r.center().y),
                Align2::RIGHT_CENTER,
                tf!("{} kez · {}", "{}× · {}", t.plays, hours_text(t.ms)),
                theme::regular(13.0),
                p.secondary,
            );
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::PlayId(t.id));
            }
        }
    }

    fn stats_side(&mut self, ui: &mut egui::Ui, s: &crate::stats::Summary) {
        let p = theme::p();
        // son 30 gün
        ui.label(
            RichText::new(t!("SON 30 GÜN", "LAST 30 DAYS"))
                .font(theme::bold(12.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 110.0), Sense::hover());
        let max = s.days.iter().copied().max().unwrap_or(1).max(1);
        let n = s.days.len().max(1) as f32;
        let bw = r.width() / n;
        for (i, m) in s.days.iter().enumerate() {
            let h = (r.height() - 16.0) * *m as f32 / max as f32;
            let b = Rect::from_min_max(
                pos2(r.left() + i as f32 * bw + 1.0, r.bottom() - 16.0 - h),
                pos2(r.left() + (i as f32 + 1.0) * bw - 1.0, r.bottom() - 16.0),
            );
            ui.painter().rect_filled(
                b,
                1.0,
                if i + 1 == s.days.len() {
                    p.accent
                } else {
                    theme::mix(p.accent, p.surface, 0.45)
                },
            );
            let col = Rect::from_min_max(pos2(b.left(), r.top()), pos2(b.right(), r.bottom()));
            ui.interact(col, ui.id().with(("day", i)), Sense::hover())
                .on_hover_text(tf!(
                    "{} gün önce: {} dk",
                    "{} days ago: {} min",
                    s.days.len() - 1 - i,
                    m
                ));
        }
        ui.painter().text(
            r.left_bottom(),
            Align2::LEFT_BOTTOM,
            t!("30 gün önce", "30 days ago"),
            theme::regular(11.0),
            p.secondary,
        );
        ui.painter().text(
            r.right_bottom(),
            Align2::RIGHT_BOTTOM,
            t!("bugün", "today"),
            theme::regular(11.0),
            p.secondary,
        );
        ui.add_space(24.0);

        // saatlere göre
        ui.label(
            RichText::new(t!("GÜNÜN SAATLERİ", "TIME OF DAY"))
                .font(theme::bold(12.0))
                .color(p.text),
        );
        ui.add_space(8.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 110.0), Sense::hover());
        let max = s.hours.iter().copied().max().unwrap_or(1).max(1);
        let bw = r.width() / 24.0;
        for (h, ms) in s.hours.iter().enumerate() {
            let hh = (r.height() - 16.0) * *ms as f32 / max as f32;
            let b = Rect::from_min_max(
                pos2(r.left() + h as f32 * bw + 1.0, r.bottom() - 16.0 - hh),
                pos2(r.left() + (h as f32 + 1.0) * bw - 1.0, r.bottom() - 16.0),
            );
            ui.painter().rect_filled(b, 1.0, p.accent);
        }
        for h in [0usize, 6, 12, 18] {
            ui.painter().text(
                pos2(r.left() + h as f32 * bw, r.bottom()),
                Align2::LEFT_BOTTOM,
                format!("{h:02}"),
                theme::regular(11.0),
                p.secondary,
            );
        }
        let peak = s
            .hours
            .iter()
            .enumerate()
            .max_by_key(|(_, v)| **v)
            .map_or(0, |(h, _)| h);
        ui.add_space(10.0);
        ui.label(
            RichText::new(tf!(
                "En çok {:02}:00 civarı dinliyorsun.",
                "You listen most around {:02}:00.",
                peak
            ))
            .size(13.0)
            .color(p.secondary),
        );
    }
}

/// Bir yılın takvimi: her sütun bir hafta, her kare bir gün; koyuluk o gün dinlenen süre
fn heatmap(ui: &mut egui::Ui, year: &[u64]) {
    let p = theme::p();
    let active = year.iter().filter(|m| **m > 0).count();
    let total: u64 = year.iter().sum();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(t!("Yılın takvimi", "Your year in days"))
                .font(theme::bold(18.0))
                .color(p.text),
        );
        ui.label(
            RichText::new(tf!(
                "{} günde {} dakika",
                "{} days, {} minutes",
                active,
                thousands(total)
            ))
            .size(13.0)
            .color(p.secondary),
        );
    });
    ui.add_space(10.0);
    const LEFT: f32 = 34.0;
    const TOP: f32 = 18.0;
    let weeks = crate::stats::WEEKS as f32;
    let step = ((ui.available_width() - LEFT) / weeks).clamp(9.0, 19.0);
    let (r, resp) = ui.allocate_exact_size(vec2(LEFT + step * weeks, TOP + step * 7.0), Sense::hover());
    let first = (super::pages::now_unix() + crate::stats::local_offset()).div_euclid(86_400)
        - (year.len() as i64 - 1);
    // en çok dinlenen birkaç gün ötekileri soldurmasın: tavan, en üstteki yirmide birin sınırı
    let mut sorted: Vec<u64> = year.iter().copied().filter(|m| *m > 0).collect();
    sorted.sort_unstable();
    let top = sorted
        .get(sorted.len() * 19 / 20)
        .or(sorted.last())
        .copied()
        .unwrap_or(1)
        .max(1) as f32;
    let cell = |i: usize| {
        let (w, d) = ((i / 7) as f32, (i % 7) as f32);
        Rect::from_min_size(
            r.min + vec2(LEFT + w * step, TOP + d * step),
            vec2(step - 2.5, step - 2.5),
        )
    };
    let pt = ui.painter();
    for (i, m) in year.iter().enumerate() {
        let c = if *m == 0 {
            p.card
        } else {
            let k = (*m as f32 / top).clamp(0.0, 1.0).sqrt();
            theme::mix(theme::mix(p.accent, p.bg, 0.78), p.accent, k)
        };
        pt.rect_filled(cell(i), theme::r(1.0, 3.0), c);
        let (_, month, day) = civil(first + i as i64);
        // ayın ilk haftasının üstüne ayın adı
        if i % 7 == 0 && day <= 7 {
            let name: String = super::card::month_name(month).chars().take(3).collect();
            pt.text(
                pos2(cell(i).left(), r.top()),
                Align2::LEFT_TOP,
                name,
                theme::regular(11.0),
                p.secondary,
            );
        }
    }
    for (d, name) in [
        (0, t!("Pzt", "Mon")),
        (2, t!("Çar", "Wed")),
        (4, t!("Cum", "Fri")),
        (6, t!("Paz", "Sun")),
    ] {
        pt.text(
            pos2(r.left(), cell(d).center().y),
            Align2::LEFT_CENTER,
            name,
            theme::regular(11.0),
            p.secondary,
        );
    }
    // altındaki gün
    let over = resp.hover_pos().and_then(|q| {
        let at = (q - r.min - vec2(LEFT, TOP)) / step;
        (at.x >= 0.0 && at.y >= 0.0 && at.y < 7.0).then_some(at.x as usize * 7 + at.y as usize)
    });
    if let Some((i, m)) = over.and_then(|i| Some((i, *year.get(i)?))) {
        let c = cell(i);
        ui.painter()
            .rect_stroke(c, theme::r(1.0, 3.0), egui::Stroke::new(1.5_f32, p.text));
        let (_, month, day) = civil(first + i as i64);
        resp.on_hover_text_at_pointer(tf!(
            "{}: {} dk",
            "{}: {} min",
            super::card::date_text(month, day),
            m
        ));
    }
}
