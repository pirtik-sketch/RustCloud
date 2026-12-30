//! Rust, app/card.rs, "2026 özetim" paylaşım resmi — 1080×1920, hikâye boyu. Ekran dışında çizilir (raster.rs),
//! renkleri o anki temadan alır.

use crate::ambient;
use crate::fonts::Fonts;
use crate::raster;
use crate::stats::{Clock, Recap};
use crate::theme::{self, Palette};
use crate::util::thousands;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, FontId, Painter, Pos2, Rect, Rounding, TextureHandle, Vec2,
};
use std::collections::HashMap;

/// Nokta cinsinden boy; resim iki katı çözünürlükte
const SIZE: Vec2 = vec2(540.0, 960.0);
const SCALE: f32 = 2.0;
const PAD: f32 = 34.0;

/// Kapaklar: adres → resim
pub type Covers = HashMap<String, ColorImage>;

pub fn month_name(m: u32) -> &'static str {
    const TR: [&str; 12] = [
        "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım",
        "Aralık",
    ];
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let k = (m.clamp(1, 12) - 1) as usize;
    if crate::i18n::en() {
        EN[k]
    } else {
        TR[k]
    }
}

pub fn date_text(m: u32, d: u32) -> String {
    if crate::i18n::en() {
        format!("{} {d}", month_name(m))
    } else {
        format!("{d} {}", month_name(m))
    }
}

pub fn clock_name(c: Clock) -> &'static str {
    match c {
        Clock::Night => t!("Gece kuşu", "Night owl"),
        Clock::Morning => t!("Sabah insanı", "Early bird"),
        Clock::Day => t!("Gündüzcü", "Daytime listener"),
        Clock::Evening => t!("Akşamcı", "Evening person"),
    }
}

pub fn hours_text(ms: u64) -> String {
    let mins = ms / 60_000;
    if mins >= 60 {
        tf!("{} sa {} dk", "{} h {} min", mins / 60, mins % 60)
    } else {
        tf!("{} dk", "{} min", mins)
    }
}

struct Pen<'a> {
    pt: &'a Painter,
    pal: &'a Palette,
}

impl Pen<'_> {
    /// Tek satır; sığmazsa "…" ile kesilir. Çizilen alanı döndürür.
    fn text(&self, at: Pos2, anchor: Align2, s: &str, font: FontId, c: Color32, max: f32) -> Rect {
        let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), font, c);
        job.wrap = egui::text::TextWrapping::truncate_at_width(max);
        let g = self.pt.layout_job(job);
        let r = anchor.anchor_size(at, g.size());
        self.pt.galley(r.min, g, c);
        r
    }

    fn panel(&self, r: Rect, rad: f32) {
        let a = if self.pal.dark { 17 } else { 130 };
        let c = if self.pal.dark {
            self.pal.text
        } else {
            Color32::WHITE
        };
        self.pt.rect_filled(r, rad, theme::film(c, a));
    }

    fn cover(&self, r: Rect, rad: f32, tex: Option<&TextureHandle>, seed: u64) {
        match tex {
            Some(t) => {
                let mut s = egui::epaint::RectShape::filled(r, Rounding::same(rad), Color32::WHITE);
                s.fill_texture_id = t.id();
                s.uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                self.pt.add(s);
            }
            None => {
                self.pt.rect_filled(r, rad, super::widgets::placeholder(seed));
            }
        }
    }
}

/// Resmi üret. Yazı tiplerini okuyup çizdiği için yarım saniye kadar sürebilir: arka planda çağır.
pub fn render(rc: &Recap, pal: &Palette, covers: Covers) -> ColorImage {
    let ctx = egui::Context::default();
    let mut fonts = Fonts::install(&ctx, "");
    let artists = rc.sum.artists.iter().take(5).map(|a| a.name.as_str());
    let tracks = rc.sum.tracks.iter().take(5);
    fonts.check(
        &ctx,
        artists.chain(tracks.flat_map(|t| [t.title.as_str(), t.artist.as_str()])),
    );
    let tex: HashMap<String, TextureHandle> = covers
        .into_iter()
        .map(|(k, img)| {
            let t = ctx.load_texture(k.clone(), img, egui::TextureOptions::LINEAR);
            (k, t)
        })
        .collect();
    raster::paint(&ctx, SIZE, SCALE, pal.bg, |pt, r| {
        draw(&Pen { pt, pal }, r, rc, &tex)
    })
}

fn draw(pen: &Pen, r: Rect, rc: &Recap, tex: &HashMap<String, TextureHandle>) {
    let (pt, p) = (pen.pt, pen.pal);
    let (l, w) = (r.left() + PAD, r.width() - 2.0 * PAD);
    let k = theme::glow_strength(p.dark) * if p.dark { 2.3 } else { 1.5 };
    ambient::paint_glow(pt, r, p.bg, &p.glow, 0.0, k);

    // üst: logo ve yıl
    for (i, h) in [0.35f32, 0.55, 0.8, 1.0, 0.75, 0.5].iter().enumerate() {
        let x = l + i as f32 * 5.4;
        let base = r.top() + 58.0;
        pt.rect_filled(
            Rect::from_min_max(pos2(x, base - 22.0 * h), pos2(x + 3.5, base)),
            1.5,
            p.accent,
        );
    }
    let base = r.top() + 47.0;
    let bold = theme::bold;
    pen.text(
        pos2(l + 42.0, base),
        Align2::LEFT_CENTER,
        "RustCloud",
        bold(20.0),
        p.text,
        200.0,
    );
    let year = tf!("{} özetim", "My {}", rc.year);
    let yr = pen.text(
        pos2(l + w - 16.0, base),
        Align2::RIGHT_CENTER,
        &year,
        bold(16.0),
        p.text,
        200.0,
    );
    pt.rect_stroke(
        yr.expand2(vec2(14.0, 8.0)),
        18.0,
        egui::Stroke::new(1.5_f32, theme::fade(p.text, 0.35)),
    );

    // büyük sayı
    let y = r.top() + 104.0;
    let n = thousands(rc.minutes());
    let size = if n.len() > 6 { 92.0 } else { 108.0 };
    let nr = pen.text(pos2(l - 4.0, y), Align2::LEFT_TOP, &n, bold(size), p.accent, w);
    let word = t!("dakika müzik dinledim", "minutes of music");
    let wr = pen.text(
        pos2(l, nr.bottom() - 4.0),
        Align2::LEFT_TOP,
        word,
        bold(25.0),
        p.text,
        w,
    );
    let more = tf!(
        "{} dinleme  ·  {} parça  ·  {} sanatçı",
        "{} plays  ·  {} tracks  ·  {} artists",
        thousands(rc.sum.plays as u64),
        thousands(rc.sum.tracks.len() as u64),
        thousands(rc.sum.artists.len() as u64)
    );
    let mr = pen.text(
        pos2(l, wr.bottom() + 6.0),
        Align2::LEFT_TOP,
        &more,
        theme::regular(16.0),
        p.secondary,
        w,
    );

    // bir numara
    let top = Rect::from_min_size(pos2(l, mr.bottom() + 22.0), vec2(w, 132.0));
    pen.panel(top, 22.0);
    if let Some(a) = rc.sum.artists.first() {
        let av = Rect::from_min_size(top.min + vec2(14.0, 14.0), vec2(104.0, 104.0));
        pen.cover(av, 16.0, a.art.as_ref().and_then(|u| tex.get(u)), 7);
        let x = av.right() + 18.0;
        let tw = top.right() - x - 16.0;
        let label = t!("EN ÇOK DİNLEDİĞİM", "MY NUMBER ONE");
        pen.text(
            pos2(x, top.top() + 22.0),
            Align2::LEFT_TOP,
            label,
            bold(12.5),
            p.accent,
            tw,
        );
        pen.text(
            pos2(x, top.top() + 41.0),
            Align2::LEFT_TOP,
            &a.name,
            bold(29.0),
            p.text,
            tw,
        );
        let sub = tf!("{} · {} dinleme", "{} · {} plays", hours_text(a.ms), a.plays);
        pen.text(
            pos2(x, top.top() + 84.0),
            Align2::LEFT_TOP,
            &sub,
            theme::regular(16.0),
            p.secondary,
            tw,
        );
    }

    // iki sütun
    let y = top.bottom() + 24.0;
    let col = (w - 26.0) / 2.0;
    let names: Vec<(String, String)> = rc
        .sum
        .artists
        .iter()
        .take(5)
        .map(|a| (a.name.clone(), hours_text(a.ms)))
        .collect();
    column(pen, pos2(l, y), col, t!("Sanatçılar", "Artists"), &names);
    let songs: Vec<(String, String)> = rc
        .sum
        .tracks
        .iter()
        .take(5)
        .map(|t| (t.title.clone(), t.artist.clone()))
        .collect();
    let end = column(
        pen,
        pos2(l + col + 26.0, y),
        col,
        t!("Parçalar", "Tracks"),
        &songs,
    );

    // üç küçük kutu
    let (bm, bd, mins) = rc.best_day;
    let boxes = [
        (
            date_text(bm, bd),
            tf!("en dolu günüm, {} dk", "busiest day, {} min", mins),
        ),
        (
            tf!("{} gün", "{} days", rc.streak),
            t!("aralıksız müzik", "in a row").to_owned(),
        ),
        (
            clock_name(rc.clock()).to_owned(),
            t!("müzik saatim", "my music time").to_owned(),
        ),
    ];
    let bw = (w - 20.0) / 3.0;
    let y = end + 8.0;
    months(
        pen,
        Rect::from_min_max(pos2(l, y + 62.0 + 22.0), pos2(l + w, r.bottom() - 54.0)),
        rc,
    );
    for (i, (big, small)) in boxes.iter().enumerate() {
        let b = Rect::from_min_size(pos2(l + i as f32 * (bw + 10.0), y), vec2(bw, 62.0));
        pen.panel(b, 14.0);
        let c = b.center().x;
        pen.text(
            pos2(c, b.top() + 11.0),
            Align2::CENTER_TOP,
            big,
            bold(16.5),
            p.text,
            bw - 14.0,
        );
        pen.text(
            pos2(c, b.top() + 36.0),
            Align2::CENTER_TOP,
            small,
            theme::regular(11.5),
            p.secondary,
            bw - 12.0,
        );
    }

    let foot = t!(
        "RustCloud'da kayıtlı dinlemelerimden",
        "from the plays RustCloud recorded"
    );
    pen.text(
        pos2(r.center().x, r.bottom() - 20.0),
        Align2::CENTER_BOTTOM,
        foot,
        theme::regular(12.0),
        theme::fade(p.secondary, 0.8),
        w,
    );
}

/// Numaralı liste; bittiği yeri döndürür
fn column(pen: &Pen, at: Pos2, w: f32, title: &str, rows: &[(String, String)]) -> f32 {
    let p = pen.pal;
    pen.text(at, Align2::LEFT_TOP, title, theme::bold(17.0), p.text, w);
    let mut y = at.y + 31.0;
    for i in 0..5 {
        if let Some((name, sub)) = rows.get(i) {
            let n = (i + 1).to_string();
            pen.text(
                pos2(at.x, y + 7.0),
                Align2::LEFT_TOP,
                &n,
                theme::bold(17.0),
                p.accent,
                20.0,
            );
            let x = at.x + 24.0;
            pen.text(
                pos2(x, y),
                Align2::LEFT_TOP,
                name,
                theme::bold(15.0),
                p.text,
                w - 24.0,
            );
            let small = theme::regular(12.5);
            pen.text(
                pos2(x, y + 19.0),
                Align2::LEFT_TOP,
                sub,
                small,
                p.secondary,
                w - 24.0,
            );
        }
        y += 41.0;
    }
    y
}

/// Aylara göre çubuklar
fn months(pen: &Pen, r: Rect, rc: &Recap) {
    let (pt, p) = (pen.pt, pen.pal);
    let max = rc.months.iter().copied().max().unwrap_or(0).max(1) as f32;
    let step = r.width() / 12.0;
    for (i, m) in rc.months.iter().enumerate() {
        let f = *m as f32 / max;
        let x = r.left() + (i as f32 + 0.5) * step;
        let h = 5.0 + (r.height() - 26.0) * f;
        let b = Rect::from_min_max(
            pos2(x - step * 0.32, r.bottom() - 20.0 - h),
            pos2(x + step * 0.32, r.bottom() - 20.0),
        );
        let c = if f >= 1.0 {
            p.accent
        } else if *m > 0 {
            theme::fade(p.accent, 0.42)
        } else {
            theme::fade(p.text, 0.14)
        };
        pt.rect_filled(b, 5.0, c);
        let first: String = month_name(i as u32 + 1).chars().take(1).collect();
        pt.text(
            pos2(x, r.bottom()),
            Align2::CENTER_BOTTOM,
            first,
            theme::bold(12.0),
            p.secondary,
        );
    }
}
