//! Rust, app/sharecard.rs, şarkının paylaşım resmi — hikâye (1080×1920) ya da kare; kapak, plak ya da seçilen söz
//! satırları. Zemini kapağın renklerinden gelir, ekran dışında çizilir (raster.rs).

use super::widgets::{self, one_line};
use super::{looks, App, Msg};
use crate::fonts::Fonts;
use crate::icons::{self, Icon};
use crate::qr::Qr;
use crate::sc::Track;
use crate::theme::{self, film};
use crate::util::fmt_time;
use crate::{ambient, clip, local, lyrics, raster};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, FontId, Key, Painter, Pos2, Rect, RichText, Rounding,
    Sense, TextureHandle, Vec2,
};
use std::ops::Range;
use std::sync::Arc;

const STORY: Vec2 = vec2(540.0, 960.0);
const SQUARE: Vec2 = vec2(540.0, 540.0);
const SCALE: f32 = 2.0;
const PAD: f32 = 52.0;
/// Resme en çok bu kadar söz satırı sığar
const LINES: usize = 4;
const BARS: usize = 72;
/// Dalga formunda boyanmış görünen kısım
const PLAYED: f32 = 0.38;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Look {
    Cover,
    Vinyl,
    Words,
}

/// Resmi değiştiren seçimler
#[derive(Clone, PartialEq, Debug)]
struct Options {
    look: Look,
    square: bool,
    code: bool,
    lines: Range<usize>,
}

/// İnternetten bir kez gelenler
#[derive(Default)]
pub(super) struct Parts {
    cover: Option<ColorImage>,
    wave: Vec<f32>,
}

pub(super) struct ShareCard {
    track: Track,
    want: Options,
    /// son çizilen ve çizilmekte olan
    shown: Option<Options>,
    busy: Option<Options>,
    parts: Option<Arc<Parts>>,
    /// None: aranıyor
    lines: Option<Vec<String>>,
    img: Option<(Box<ColorImage>, TextureHandle)>,
    seq: u64,
}

/// Arka plandaki çizim için gereken her şey
struct Job {
    title: String,
    artist: String,
    link: String,
    ms: u64,
    lines: Vec<String>,
    parts: Arc<Parts>,
    o: Options,
}

/// Aralığı tıklanan satıra göre değiştir: bitişikse uzar, ucundaysa kısalır, değilse oradan başlar
fn pick_line(r: &Range<usize>, i: usize) -> Range<usize> {
    let long = r.len();
    match i {
        _ if long > 1 && i == r.start => r.start + 1..r.end,
        _ if long > 1 && i + 1 == r.end => r.start..r.end - 1,
        _ if long < LINES && i + 1 == r.start => i..r.end,
        _ if long < LINES && i == r.end => r.start..r.end + 1,
        _ => i..i + 1,
    }
}

// ---------------------------------------------------------------- resim

struct Pen<'a> {
    q: &'a Painter,
    cover: Option<&'a TextureHandle>,
    code: Option<&'a TextureHandle>,
    accent: Color32,
    job: &'a Job,
}

const INK: Color32 = Color32::WHITE;

fn soft(a: u8) -> Color32 {
    film(Color32::WHITE, a)
}

impl Pen<'_> {
    /// En çok `rows` satır; bittiği yeri döndürür
    fn text(&self, at: Pos2, anchor: Align2, s: &str, font: FontId, c: Color32, w: f32, rows: usize) -> Rect {
        let mut job = egui::text::LayoutJob::simple(s.to_owned(), font, c, w);
        job.wrap.max_rows = rows;
        job.wrap.break_anywhere = false;
        job.halign = anchor.x();
        let g = self.q.layout_job(job);
        let x = match anchor.x() {
            egui::Align::Min => at.x,
            // ortalanmış galley'in başı ortasıdır
            _ => at.x,
        };
        let y = match anchor.y() {
            egui::Align::Min => at.y,
            egui::Align::Center => at.y - g.size().y / 2.0,
            egui::Align::Max => at.y - g.size().y,
        };
        let r = Rect::from_min_size(pos2(at.x, y), g.size());
        self.q.galley(pos2(x, y), g, c);
        r
    }

    fn picture(&self, r: Rect, rad: f32) {
        widgets::shadow(self.q, r, rad, 46.0, 130);
        match self.cover {
            Some(t) => {
                let mut s = egui::epaint::RectShape::filled(r, Rounding::same(rad), Color32::WHITE);
                s.fill_texture_id = t.id();
                s.uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                self.q.add(s);
            }
            None => {
                self.q.rect_filled(r, rad, theme::darken(self.accent, 0.8));
                let at = Rect::from_center_size(r.center(), r.size() * 0.3);
                icons::paint(self.q, Icon::Viz, at, soft(190));
            }
        }
        self.q.rect_stroke(r, rad, egui::Stroke::new(1.0_f32, soft(28)));
    }

    fn wave(&self, r: Rect) {
        let wave = &self.job.parts.wave;
        let step = r.width() / BARS as f32;
        for i in 0..BARS {
            // dalga formu olmayan şarkıda sakin bir desen
            let calm = || 0.35 + 0.25 * (i as f32 * 0.43).sin() * (i as f32 * 0.17).cos();
            let v = wave.get(i).copied().unwrap_or_else(calm).clamp(0.05, 1.0);
            let c = pos2(r.left() + (i as f32 + 0.5) * step, r.center().y);
            let bar = Rect::from_center_size(c, vec2(step * 0.62, (r.height() * v).max(3.0)));
            let on = (i as f32 + 0.5) / (BARS as f32) < PLAYED;
            self.q
                .rect_filled(bar, step * 0.31, if on { self.accent } else { soft(92) });
        }
    }

    fn times(&self, r: Rect) {
        let ms = self.job.ms;
        if ms == 0 {
            return;
        }
        let font = theme::regular(14.0);
        let at = fmt_time((ms as f32 * PLAYED) as u64);
        self.q
            .text(r.left_bottom(), Align2::LEFT_TOP, at, font.clone(), soft(170));
        self.q
            .text(r.right_bottom(), Align2::RIGHT_TOP, fmt_time(ms), font, soft(170));
    }

    /// Altta uygulamanın adı; istenirse sağda karekod
    fn foot(&self, r: Rect) {
        let y = r.bottom() - 46.0;
        for (i, h) in [0.35f32, 0.55, 0.8, 1.0, 0.75, 0.5].iter().enumerate() {
            let x = r.left() + PAD + i as f32 * 4.6;
            let bar = Rect::from_min_max(pos2(x, y + 8.0 - 19.0 * h), pos2(x + 3.0, y + 8.0));
            self.q.rect_filled(bar, 1.5, self.accent);
        }
        let name = pos2(r.left() + PAD + 36.0, y);
        self.q
            .text(name, Align2::LEFT_CENTER, "RustCloud", theme::bold(17.0), INK);
        if let Some(t) = self.code {
            let side = 92.0;
            let min = pos2(r.right() - PAD - side, r.bottom() - 34.0 - side);
            let box_ = Rect::from_min_size(min, vec2(side, side));
            self.q.rect_filled(box_, 12.0, Color32::WHITE);
            let n = t.size()[0] as f32;
            let inner = box_.shrink(side * 2.5 / (n + 5.0));
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            self.q.image(t.id(), inner, uv, Color32::WHITE);
        } else if !self.job.link.is_empty() {
            let text = self
                .job
                .link
                .trim_start_matches("https://")
                .trim_start_matches("www.");
            let mut job =
                egui::text::LayoutJob::simple_singleline(text.to_owned(), theme::regular(13.5), soft(165));
            job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 2.0 * PAD - 150.0);
            let g = self.q.layout_job(job);
            let at = pos2(r.right() - PAD - g.size().x, y - g.size().y / 2.0);
            self.q.galley(at, g, soft(165));
        }
    }

    /// Karekod varsa altta ona yer kalsın
    fn floor(&self, r: Rect) -> f32 {
        r.bottom() - if self.code.is_some() { 150.0 } else { 84.0 }
    }

    fn cover_look(&self, r: Rect) {
        let (j, l, w) = (self.job, r.left() + PAD, r.width() - 2.0 * PAD);
        if j.o.square {
            let side = 214.0;
            let art = Rect::from_min_size(r.min + vec2(PAD, 50.0), vec2(side, side));
            self.picture(art, 18.0);
            let (x, tw) = (art.right() + 26.0, r.right() - 34.0 - art.right() - 26.0);
            let t = self.text(
                pos2(x, art.top() + 6.0),
                Align2::LEFT_TOP,
                &j.title,
                theme::bold(27.0),
                INK,
                tw,
                4,
            );
            let at = pos2(x, t.bottom() + 8.0);
            self.text(
                at,
                Align2::LEFT_TOP,
                &j.artist,
                theme::regular(18.0),
                soft(200),
                tw,
                2,
            );
            let h = if self.code.is_some() { 78.0 } else { 104.0 };
            let wave = Rect::from_min_size(pos2(l, art.bottom() + 36.0), vec2(w, h));
            self.wave(wave);
            if self.code.is_none() {
                self.times(wave.expand2(vec2(0.0, 8.0)));
            }
            return;
        }
        let side = w;
        let art = Rect::from_min_size(pos2(l, r.top() + 108.0), vec2(side, side));
        self.picture(art, 26.0);
        let t = self.text(
            pos2(l, art.bottom() + 34.0),
            Align2::LEFT_TOP,
            &j.title,
            theme::bold(33.0),
            INK,
            w,
            2,
        );
        let at = pos2(l, t.bottom() + 7.0);
        let a = self.text(
            at,
            Align2::LEFT_TOP,
            &j.artist,
            theme::regular(21.0),
            soft(200),
            w,
            1,
        );
        let top = a.bottom() + 26.0;
        let h = (self.floor(r) - top - 34.0).clamp(44.0, 84.0);
        let wave = Rect::from_min_size(pos2(l, top), vec2(w, h));
        self.wave(wave);
        self.times(wave.expand2(vec2(0.0, 8.0)));
    }

    fn vinyl_look(&self, r: Rect) {
        let j = self.job;
        let (rad, cy, size) = if j.o.square {
            (168.0, 206.0, 25.0)
        } else {
            (222.0, 346.0, 34.0)
        };
        let c = pos2(r.center().x, r.top() + cy);
        looks::plate(self.q, self.cover.map(|t| t.id()), c, rad, -0.35, self.accent);
        let w = if j.o.square && self.code.is_some() {
            r.width() - 2.0 * PAD - 110.0
        } else {
            r.width() - 2.0 * PAD
        };
        let (x, anchor) = match j.o.square {
            true => (r.left() + PAD, Align2::LEFT_TOP),
            false => (r.center().x, Align2::CENTER_TOP),
        };
        let top = c.y + rad + if j.o.square { 20.0 } else { 46.0 };
        let rows = if j.o.square { 1 } else { 2 };
        let t = self.text(pos2(x, top), anchor, &j.title, theme::bold(size), INK, w, rows);
        let at = pos2(x, t.bottom() + 5.0);
        let a = self.text(
            at,
            anchor,
            &j.artist,
            theme::regular(size * 0.64),
            soft(200),
            w,
            1,
        );
        if !j.o.square {
            let wave = Rect::from_center_size(pos2(r.center().x, a.bottom() + 62.0), vec2(w * 0.86, 56.0));
            if wave.bottom() < self.floor(r) {
                self.wave(wave);
            }
        }
    }

    fn words_look(&self, r: Rect) {
        let (j, l, w) = (self.job, r.left() + PAD, r.width() - 2.0 * PAD);
        let side = if j.o.square { 58.0 } else { 78.0 };
        let row = if j.o.square {
            self.floor(r) - side - 10.0
        } else {
            r.top() + 84.0
        };
        let art = Rect::from_min_size(pos2(l, row), vec2(side, side));
        self.picture(art, 12.0);
        let (x, tw) = (art.right() + 18.0, r.right() - PAD - art.right() - 18.0);
        let size = if j.o.square { 17.0 } else { 21.0 };
        let mid = art.center().y;
        self.text(
            pos2(x, mid - 1.0),
            Align2::LEFT_BOTTOM,
            &j.title,
            theme::bold(size),
            INK,
            tw,
            1,
        );
        let small = theme::regular(size * 0.8);
        self.text(
            pos2(x, mid + 2.0),
            Align2::LEFT_TOP,
            &j.artist,
            small,
            soft(195),
            tw,
            1,
        );
        let area = if j.o.square {
            Rect::from_min_max(pos2(l, r.top() + 44.0), pos2(l + w, row - 26.0))
        } else {
            Rect::from_min_max(pos2(l, art.bottom() + 40.0), pos2(l + w, self.floor(r) - 10.0))
        };
        let quote = Rect::from_min_size(area.min, vec2(44.0, 34.0));
        icons::paint(self.q, Icon::Lyrics, quote, self.accent);
        let area = area.with_min_y(quote.bottom() + 20.0);
        let big = if j.o.square { 38.0 } else { 46.0 };
        // sığan en büyük punto; seçilen satırların arası, kırılan satırlarınkinden açık
        let stack = (0..15).find_map(|k| {
            let font = theme::bold(big - k as f32 * 2.0);
            let gap = font.size * 0.42;
            let rows: Vec<_> = j
                .lines
                .iter()
                .map(|l| {
                    let f = egui::TextFormat {
                        line_height: Some(font.size * 1.2),
                        ..egui::TextFormat::simple(font.clone(), INK)
                    };
                    let mut job = egui::text::LayoutJob::single_section(l.clone(), f);
                    job.wrap.max_width = w;
                    self.q.layout_job(job)
                })
                .collect();
            let high = rows.iter().map(|g| g.size().y + gap).sum::<f32>() - gap;
            (high <= area.height()).then_some((rows, gap, high))
        });
        if let Some((rows, gap, high)) = stack {
            let mut y = area.top();
            if !j.o.square {
                y += ((area.height() - high) * 0.3).max(0.0);
            }
            for g in rows {
                let step = g.size().y + gap;
                self.q.galley(pos2(l, y), g, INK);
                y += step;
            }
        }
    }
}

/// Yazı tiplerini okuyup çizer: yarım saniye kadar sürebilir, arka planda çağrılır
fn render(job: &Job) -> ColorImage {
    let ctx = egui::Context::default();
    let mut fonts = Fonts::install(&ctx, "");
    let texts = [job.title.as_str(), job.artist.as_str()];
    fonts.check(
        &ctx,
        texts.into_iter().chain(job.lines.iter().map(String::as_str)),
    );
    let linear = egui::TextureOptions::LINEAR;
    let (mut cover, mut back) = (None, None);
    let mut accent = Color32::from_rgb(255, 106, 36);
    let mut bright = 0.35;
    if let Some(img) = &job.parts.cover {
        let [w, h] = img.size;
        let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
        let n = ambient::SIZE;
        let blur = ambient::blur_cover(&rgba, w, h);
        let lit: f32 = blur.chunks_exact(4).map(|c| c[1] as f32).sum();
        bright = lit / (n * n) as f32 / 255.0;
        accent = ambient::vivid(&rgba, w, h).unwrap_or(accent);
        let small = ColorImage::from_rgba_unmultiplied([n, n], &blur);
        cover = Some(ctx.load_texture("cover", img.clone(), linear));
        back = Some(ctx.load_texture("back", small, linear));
    }
    // koyu zeminde seçilsin
    let accent = theme::mix(accent, Color32::WHITE, 0.16);
    let code = job.o.code.then(|| Qr::new(&job.link)).flatten().map(|c| {
        let n = c.size;
        let dot = |i: usize| match c.at(i % n, i / n) {
            true => Color32::from_rgb(18, 18, 20),
            false => Color32::WHITE,
        };
        let img = ColorImage {
            size: [n, n],
            pixels: (0..n * n).map(dot).collect(),
        };
        ctx.load_texture("code", img, egui::TextureOptions::NEAREST)
    });
    let size = if job.o.square { SQUARE } else { STORY };
    raster::paint(&ctx, size, SCALE, Color32::BLACK, |q, r| {
        match &back {
            Some(t) => {
                let side = size.x / size.y;
                let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(side, 1.0));
                q.image(t.id(), r, uv, Color32::WHITE);
            }
            None => widgets::dgradient(q, r, accent, theme::darken(accent, 0.3)),
        }
        let veil = |k: f32| Color32::from_black_alpha((255.0 * (k + bright * 0.34)).min(225.0) as u8);
        widgets::vgradient(q, r, veil(0.16), veil(0.46));
        let pen = Pen {
            q,
            cover: cover.as_ref(),
            code: code.as_ref(),
            accent,
            job,
        };
        match job.o.look {
            Look::Cover => pen.cover_look(r),
            Look::Vinyl => pen.vinyl_look(r),
            Look::Words => pen.words_look(r),
        }
        pen.foot(r);
    })
}

/// Resmi PNG'ye çevir
pub(super) fn png(img: &ColorImage) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    let (w, h) = (img.size[0] as u32, img.size[1] as u32);
    let mut out = std::io::Cursor::new(Vec::new());
    let (kind, format) = (image::ColorType::Rgba8, image::ImageFormat::Png);
    image::write_buffer_with_format(&mut out, &bytes, w, h, kind, format).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

// ---------------------------------------------------------------- pencere

impl App {
    pub(super) fn open_share(&mut self, t: &Track) {
        // söylenen satır çalıyorsa oradan başlasın
        let now = (self.current_id() == Some(t.id))
            .then(|| self.sung_line())
            .flatten();
        let old = self.share.as_ref().map(|s| s.want.clone());
        let want = Options {
            look: old.as_ref().map_or(Look::Cover, |o| o.look),
            square: old.as_ref().is_some_and(|o| o.square),
            code: old.is_some_and(|o| o.code),
            lines: now.map_or(0..0, |i| i..i + 1),
        };
        self.share_seq += 1;
        let seq = self.share_seq;
        self.share = Some(ShareCard {
            track: t.clone(),
            want,
            shown: None,
            busy: None,
            parts: None,
            lines: None,
            img: None,
            seq,
        });
        let (sc, t) = (self.sc.clone(), t.clone());
        self.spawn(move || {
            let cover = t
                .art_url("t500x500")
                .and_then(|u| sc.get_bytes(&u).ok())
                .and_then(|b| super::decode_art(&b))
                .map(|d| d.0);
            let wave = t
                .waveform_json_url()
                .and_then(|u| sc.waveform(&u, BARS).ok())
                .unwrap_or_default();
            Msg::ShareParts(seq, Box::new(Parts { cover, wave }))
        });
    }

    /// Çalan şarkının şu an söylenen (boş olmayan) satırı, boşlar sayılmadan
    fn sung_line(&self) -> Option<usize> {
        let super::lyricsview::LyrState::Ready(s) = &self.lyr.state else {
            return None;
        };
        let l = s
            .lyrics
            .as_ref()
            .filter(|l| l.synced && self.lyr.id == self.current_id())?;
        let i = lyrics::current_line(&l.lines, s.lyric_ms(self.pos_ms()))?;
        let full = |x: &&lyrics::Line| !x.text.trim().is_empty();
        Some(l.lines[..=i].iter().filter(full).count().saturating_sub(1))
    }

    pub(super) fn share_parts(&mut self, seq: u64, parts: Parts) {
        if let Some(s) = self.share.as_mut().filter(|s| s.seq == seq) {
            s.parts = Some(Arc::new(parts));
        }
    }

    pub(super) fn share_lines(&mut self, seq: u64, lines: Vec<String>) {
        let Some(s) = self.share.as_mut().filter(|s| s.seq == seq) else {
            return;
        };
        if s.want.lines.is_empty() || s.want.lines.end > lines.len() {
            s.want.lines = 0..lines.len().min(2);
        }
        s.lines = Some(lines);
    }

    pub(super) fn share_drawn(&mut self, seq: u64, img: Box<ColorImage>) {
        let Some(s) = self.share.as_mut().filter(|s| s.seq == seq) else {
            return;
        };
        let tex = self
            .ctx
            .load_texture("share_card", (*img).clone(), egui::TextureOptions::LINEAR);
        s.img = Some((img, tex));
        s.shown = s.busy.take();
    }

    /// Seçim değiştiyse resmi yeniden çiz; sözler yalnızca gerekince aranır
    fn share_work(&mut self) {
        let Some(s) = &mut self.share else { return };
        let (seq, t) = (s.seq, s.track.clone());
        let words = s.want.look == Look::Words;
        if words && s.lines.is_none() && !self.share_asked.contains(&seq) {
            self.share_asked = vec![seq];
            let (sc, t) = (self.sc.clone(), t.clone());
            let now = super::pages::now_unix();
            self.spawn(move || {
                let l = lyrics::load(&sc, &t, now).ok().and_then(|s| s.lyrics);
                let lines = l.map(|l| l.lines).unwrap_or_default();
                let text = lines.iter().map(|l| l.text.trim().to_owned());
                Msg::ShareLines(seq, text.filter(|t| !t.is_empty()).collect())
            });
        }
        let Some(s) = &mut self.share else { return };
        let Some(parts) = s.parts.clone().filter(|_| s.busy.is_none()) else {
            return;
        };
        if s.shown.as_ref() == Some(&s.want) || words && s.want.lines.is_empty() {
            return;
        }
        let all = s.lines.as_deref().unwrap_or_default();
        let job = Job {
            title: t.title().to_owned(),
            artist: t.artist().to_owned(),
            link: t.permalink_url.clone().unwrap_or_default(),
            ms: t.duration_ms(),
            lines: all.get(s.want.lines.clone()).unwrap_or_default().to_vec(),
            parts,
            o: s.want.clone(),
        };
        if words && job.lines.is_empty() {
            return; // sözler yolda
        }
        s.busy = Some(s.want.clone());
        self.spawn(move || Msg::ShareCard(seq, Box::new(render(&job))));
    }

    pub(super) fn share_window(&mut self, ctx: &egui::Context) {
        if self.share.is_none() {
            return;
        }
        self.share_work();
        let p = theme::p();
        let screen = ctx.screen_rect().size();
        let h = (screen.y - 190.0).clamp(330.0, 600.0);
        let w = 800.0_f32.min(screen.x - 60.0);
        let mut open = true;
        let (mut save, mut copy, mut link) = (false, false, false);
        egui::Window::new(t!("Paylaşım kartı", "Share card"))
            .id(egui::Id::new("share"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -14.0))
            .fixed_size(vec2(w, h))
            .open(&mut open)
            .show(ctx, |ui| {
                let Some(s) = &mut self.share else { return };
                let (area, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                let side = if s.want.square {
                    let k = (w - 330.0).min(h);
                    vec2(k, k)
                } else {
                    vec2(h * 9.0 / 16.0, h)
                };
                let left = Rect::from_min_size(area.min, vec2(w - 330.0, h));
                let pic = Rect::from_center_size(left.center(), side);
                match &s.img {
                    Some((_, tex)) => {
                        // yeni boy çizilene dek eskisi kendi oranında durur
                        let t = tex.size_vec2();
                        let fit = t * (side.x / t.x).min(side.y / t.y);
                        let pic = Rect::from_center_size(left.center(), fit);
                        widgets::shadow(ui.painter(), pic, 14.0, 24.0, 100);
                        egui::Image::new((tex.id(), pic.size()))
                            .rounding(theme::r(4.0, 14.0))
                            .paint_at(ui, pic);
                    }
                    None => {
                        ui.painter().rect_filled(pic, theme::r(4.0, 14.0), p.card);
                    }
                }
                if s.shown.as_ref() != Some(&s.want) {
                    let c = pic.center();
                    ui.painter()
                        .circle_filled(c, 26.0, Color32::from_black_alpha(140));
                    let at = Rect::from_center_size(c, vec2(26.0, 26.0));
                    ui.put(at, egui::Spinner::new().size(24.0).color(Color32::WHITE));
                }
                let right = Rect::from_min_max(pos2(area.right() - 300.0, area.top()), area.max);
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("share_side")
                        .max_rect(right)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                let ui = &mut ui;
                let name = format!("{} — {}", s.track.artist(), s.track.title());
                let g = one_line(ui, &name, theme::bold(14.0), p.secondary, 300.0);
                ui.label(g);
                ui.add_space(14.0);
                let head = |ui: &mut egui::Ui, text: &str| {
                    ui.label(RichText::new(text).font(theme::bold(13.5)).color(p.text));
                    ui.add_space(5.0);
                };
                head(ui, t!("Görünüm", "Style"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    for (look, name) in [
                        (Look::Cover, t!("Kapak", "Cover")),
                        (Look::Vinyl, t!("Plak", "Record")),
                        (Look::Words, t!("Söz", "Lyrics")),
                    ] {
                        if widgets::chip(ui, name, s.want.look == look).clicked() {
                            s.want.look = look;
                        }
                    }
                });
                ui.add_space(12.0);
                head(ui, t!("Boy", "Size"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    for (square, name) in [(false, t!("Hikâye", "Story")), (true, t!("Kare", "Square"))] {
                        if widgets::chip(ui, name, s.want.square == square).clicked() {
                            s.want.square = square;
                        }
                    }
                });
                ui.add_space(12.0);
                if s.track.permalink_url.is_some() {
                    ui.horizontal(|ui| {
                        widgets::toggle(ui, &mut s.want.code);
                        ui.add_space(6.0);
                        let text = t!("Karekod: okutan şarkıyı açar", "QR code that opens the song");
                        ui.label(RichText::new(text).size(13.5).color(p.text));
                    });
                    ui.add_space(12.0);
                }
                let foot = 96.0;
                if s.want.look == Look::Words {
                    head(ui, t!("Hangi satırlar? (en çok 4)", "Which lines? (up to 4)"));
                    let room = (right.bottom() - foot - ui.cursor().top()).max(60.0);
                    match &s.lines {
                        None => {
                            ui.spinner();
                        }
                        Some(l) if l.is_empty() => {
                            let text = t!(
                                "Bu şarkının sözleri bulunamadı.",
                                "No lyrics found for this song."
                            );
                            ui.label(RichText::new(text).size(13.0).color(p.secondary));
                        }
                        Some(l) => {
                            let mut pick = None;
                            egui::ScrollArea::vertical()
                                .id_salt("share_lines")
                                .max_height(room)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    for (i, line) in l.iter().enumerate() {
                                        let on = s.want.lines.contains(&i);
                                        let size = vec2(ui.available_width() - 10.0, 28.0);
                                        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                                        if s.shown.is_none() && i == s.want.lines.start {
                                            ui.scroll_to_rect(r, Some(egui::Align::Center));
                                        }
                                        if !ui.is_rect_visible(r) {
                                            continue;
                                        }
                                        let fill = match (on, resp.hovered()) {
                                            (true, _) => theme::fade(p.accent, 0.26),
                                            (_, true) => p.surface_hi,
                                            _ => Color32::TRANSPARENT,
                                        };
                                        ui.painter().rect_filled(r, theme::r(2.0, 8.0), fill);
                                        let c = if on { p.text } else { p.secondary };
                                        let g = one_line(ui, line, theme::regular(13.5), c, r.width() - 18.0);
                                        let at = pos2(r.left() + 9.0, r.center().y - g.size().y / 2.0);
                                        ui.painter().galley(at, g, c);
                                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                            pick = Some(i);
                                        }
                                    }
                                });
                            if let Some(i) = pick {
                                s.want.lines = pick_line(&s.want.lines, i);
                            }
                        }
                    }
                }
                let ready = s.img.is_some() && s.busy.is_none();
                let low = Rect::from_min_max(pos2(right.left(), right.bottom() - foot + 18.0), right.max);
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("share_foot")
                        .max_rect(low)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(ready, |ui| {
                        save = widgets::accent_button(ui, t!("Resmi kaydet", "Save image")).clicked();
                        if clip::supported() {
                            copy = widgets::pill(ui, t!("Resmi kopyala", "Copy image"), false)
                                .on_hover_text(t!(
                                    "Discord'a ya da bir sohbete yapıştır",
                                    "Paste it into Discord or a chat"
                                ))
                                .clicked();
                        }
                    });
                });
                if s.track.permalink_url.is_some() {
                    link = widgets::pill(&mut ui, t!("Bağlantıyı kopyala", "Copy the link"), false).clicked();
                }
            });
        if save {
            self.share_save();
        }
        if copy {
            self.share_copy();
        }
        if link {
            let u = self.share.as_ref().and_then(|s| s.track.permalink_url.clone());
            if let Some(u) = u {
                self.copy(u);
            }
        }
        if !open || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.share = None;
        }
    }

    fn share_save(&mut self) {
        let Some((s, (img, _))) = self.share.as_ref().and_then(|s| Some((s, s.img.as_ref()?))) else {
            return;
        };
        let name = format!("{} - {}", s.track.artist(), s.track.title());
        let name = format!("{}.png", local::safe_name(&name));
        match png(img) {
            Ok(bytes) => self.write_export(&name, bytes),
            Err(e) => self.notify(tf!("Kaydedilemedi: {}", "Couldn't save: {}", e), true),
        }
    }

    fn share_copy(&mut self) {
        let Some((img, _)) = self.share.as_ref().and_then(|s| s.img.as_ref()) else {
            return;
        };
        let done = png(img).is_ok_and(|b| clip::copy_image(self.desktop.window(), &b, img.size, &img.pixels));
        match done {
            true => self.notify(
                t!(
                    "Resim panoda, yapıştırabilirsin",
                    "Image copied, paste it anywhere"
                ),
                false,
            ),
            false => self.notify(t!("Resim kopyalanamadı", "Couldn't copy the image"), true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_picked_as_one_run() {
        assert_eq!(pick_line(&(3..4), 4), 3..5); // bitişik: uzar
        assert_eq!(pick_line(&(3..5), 2), 2..5);
        assert_eq!(pick_line(&(2..5), 2), 3..5); // uçtan: kısalır
        assert_eq!(pick_line(&(2..5), 4), 2..4);
        assert_eq!(pick_line(&(2..6), 6), 6..7); // dördü geçmez, oradan başlar
        assert_eq!(pick_line(&(2..4), 9), 9..10);
        assert_eq!(pick_line(&(3..4), 3), 3..4); // tek satır kalır
    }
}
