//! Rust, app/story.rs, "Anıların" sayfası — geçmişteki bugünler, ilkler, unutulan şarkılar, notlar ve rozetler; yeni rozet
//! kazanınca üstten inen kart. Her şey bu bilgisayardaki dinleme kaydından (bkz. memories.rs, badges.rs).

use super::card::{date_text, hours_text};
use super::explore::Fun;
use super::origin::Origin;
use super::pages::{now_unix, Act};
use super::widgets::{self, one_line};
use super::{App, Msg, Page, View};
use crate::badges::{self, Badge, Kind, Seen};
use crate::icons::{self, Icon};
use crate::memories::{self, Memories, Moment, Song, Then, What, When};
use crate::stats;
use crate::theme;
use crate::util::{civil, thousands};
use eframe::egui::{
    self, epaint, pos2, vec2, Color32, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2,
};
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Yeni rozet kartı bu kadar görünür
const POP: f32 = 7.0;
/// Bir günü ya da unutulanları çalarken en çok bu kadar şarkı
const MANY: usize = 100;

pub(super) struct Data {
    pub mem: Memories,
    pub badges: Vec<Badge>,
}

#[derive(Default)]
pub(super) struct Story {
    pub data: Option<Rc<Data>>,
    /// yeni rozet, kaç tane daha var, ne zaman geldi
    pop: Option<(Badge, usize, Instant)>,
    /// çalınmak üzere şarkıları toplanan gün
    busy: bool,
}

pub(super) fn badge_name(k: Kind) -> &'static str {
    match k {
        Kind::Hours => t!("Kulak dostu", "Good company"),
        Kind::Streak => t!("Seri", "On a roll"),
        Kind::Artists => t!("Meraklı", "Curious"),
        Kind::Songs => t!("Koleksiyoncu", "Collector"),
        Kind::Loop => t!("Takıntı", "On repeat"),
        Kind::Night => t!("Gece kuşu", "Night owl"),
        Kind::Dawn => t!("Erkenci", "Early bird"),
        Kind::Marathon => t!("Maraton", "Marathon"),
        Kind::Fan => t!("Sadık dinleyici", "Loyal fan"),
        Kind::NewYear => t!("İlk nota", "First note"),
        Kind::Quiz => t!("Keskin kulak", "Sharp ears"),
        Kind::Line => t!("Söz bende", "Word perfect"),
    }
}

fn badge_about(k: Kind) -> &'static str {
    match k {
        Kind::Hours => t!("Toplam dinleme süren", "Your total listening time"),
        Kind::Streak => t!("Üst üste müzikli günler", "Days in a row with music"),
        Kind::Artists => t!("Dinlediğin farklı sanatçılar", "Different artists you played"),
        Kind::Songs => t!("Dinlediğin farklı şarkılar", "Different songs you played"),
        Kind::Loop => t!("Bir şarkıyı aynı gün kaç kez", "One song, times in one day"),
        Kind::Night => t!("Gece 12 ile 5 arası", "Between midnight and 5"),
        Kind::Dawn => t!("Sabah 5-8 arası, kaç gün", "Mornings with music, 5 to 8"),
        Kind::Marathon => t!("Bir günde en uzun dinleyişin", "Your longest day of listening"),
        Kind::Fan => t!("Bir sanatçıyla geçen süre", "Time spent with one artist"),
        Kind::NewYear => t!("Yeni yılı müzikle karşılamak", "Music at the stroke of midnight"),
        Kind::Quiz => t!("Şarkı bilmecede en iyi puanın", "Your best in Name that song"),
        Kind::Line => t!("Sözü tamamlada en iyi puanın", "Your best in Finish the lyric"),
    }
}

fn badge_icon(k: Kind) -> Icon {
    match k {
        Kind::Hours => Icon::Headphones,
        Kind::Streak => Icon::Flame,
        Kind::Artists => Icon::People,
        Kind::Songs => Icon::Library,
        Kind::Loop => Icon::RepeatOne,
        Kind::Night => Icon::Moon,
        Kind::Dawn => Icon::Sun,
        Kind::Marathon => Icon::Clock,
        Kind::Fan => Icon::Heart,
        Kind::NewYear => Icon::Sparkle,
        Kind::Quiz => Icon::Quiz,
        Kind::Line => Icon::Lyrics,
    }
}

fn level_name(level: usize) -> &'static str {
    match level {
        1 => t!("Bronz", "Bronze"),
        2 => t!("Gümüş", "Silver"),
        3 => t!("Altın", "Gold"),
        4 => t!("Elmas", "Diamond"),
        5 => t!("Efsane", "Legend"),
        _ => "",
    }
}

/// Kademenin renkleri: parlak, koyu, simge
fn metal(level: usize) -> [Color32; 3] {
    let c = match level {
        1 => [0xf0b48a, 0x9c5a32, 0x5a2c12],
        2 => [0xf4f7fb, 0x97a3b4, 0x46505f],
        3 => [0xffe89a, 0xd59413, 0x6e4404],
        4 => [0xc9f7ff, 0x4aa3e6, 0x0d4379],
        _ => [0xffb3e6, 0x7c4dff, 0x2d0f73],
    };
    c.map(theme::from_u32)
}

fn amount(k: Kind, v: u64) -> String {
    if k.is_time() {
        let (h, m) = (v / 60, v % 60);
        if h > 0 && m == 0 {
            return tf!("{} sa", "{} h", thousands(h));
        }
        return hours_text(v * 60_000);
    }
    thousands(v)
}

pub(super) fn weekday(day: i64) -> &'static str {
    // 1970-01-01 perşembeydi
    match (day + 3).rem_euclid(7) {
        0 => t!("Pazartesi", "Monday"),
        1 => t!("Salı", "Tuesday"),
        2 => t!("Çarşamba", "Wednesday"),
        3 => t!("Perşembe", "Thursday"),
        4 => t!("Cuma", "Friday"),
        5 => t!("Cumartesi", "Saturday"),
        _ => t!("Pazar", "Sunday"),
    }
}

fn when_name(w: When) -> String {
    match w {
        When::Week => t!("Geçen hafta bugün", "A week ago today").into(),
        When::Month => t!("Geçen ay bugün", "A month ago today").into(),
        When::ThreeMonths => t!("3 ay önce bugün", "3 months ago today").into(),
        When::HalfYear => t!("6 ay önce bugün", "6 months ago today").into(),
        When::Years(1) => t!("Geçen yıl bugün", "A year ago today").into(),
        When::Years(n) => tf!("{} yıl önce bugün", "{} years ago today", n),
    }
}

/// "2027'nin" ama "2026'nın": yılın son hecesine göre
fn year_of(y: i64) -> String {
    let end = match y % 10 {
        1 | 5 | 8 => "in",
        2 | 7 => "nin",
        3 | 4 => "ün",
        6 => "nın",
        9 => "un",
        _ => match y % 100 {
            0 if y % 1000 == 0 => "in",
            0 => "ün",
            10 | 30 => "un",
            20 | 50 => "nin",
            40 | 60 | 90 => "ın",
            _ => "in",
        },
    };
    format!("{y}'{end}")
}

fn what_name(w: What) -> String {
    match w {
        What::FirstOfYear(y) => {
            if crate::i18n::en() {
                format!("First song of {y}")
            } else {
                format!("{} ilk şarkısı", year_of(y))
            }
        }
        What::LastOfYear(y) => {
            if crate::i18n::en() {
                format!("Last song of {y}")
            } else {
                format!("{} son şarkısı", year_of(y))
            }
        }
        What::FirstEver => t!("Buradaki ilk şarkın", "Your first song here").into(),
        What::Met(_) => t!("En sevdiğinle tanışman", "How you met your favourite").into(),
    }
}

/// Dönmüş metin
fn turned(p: &egui::Painter, at: Pos2, g: std::sync::Arc<egui::Galley>, pivot: Pos2, angle: f32, c: Color32) {
    let at = pivot + egui::emath::Rot2::from_angle(angle) * (at - pivot);
    p.add(epaint::TextShape::new(at, g, c).with_angle(angle));
}

/// Kenarları dalgalı disk
fn wavy(p: &egui::Painter, c: Pos2, r: f32, depth: f32, color: impl Fn(Vec2) -> Color32) {
    const N: usize = 96;
    let mut m = Mesh::default();
    m.colored_vertex(c, color(Vec2::ZERO));
    for i in 0..N {
        let a = i as f32 / N as f32 * TAU;
        let d = Vec2::angled(a);
        m.colored_vertex(c + d * (r + depth * (a * 12.0).cos()), color(d));
    }
    for i in 0..N as u32 {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % N as u32);
    }
    p.add(Shape::mesh(m));
}

/// Madalya; `shine` 0..1 arasında üstünden ışık geçer
pub(super) fn medal(p: &egui::Painter, c: Pos2, r: f32, icon: Icon, level: usize, shine: Option<f32>) {
    let th = theme::p();
    if level == 0 {
        p.circle_filled(c, r * 0.9, theme::mix(th.bg, th.text, 0.07));
        let sign = Rect::from_center_size(c, vec2(r, r) * 0.8);
        icons::paint(p, icon, sign, theme::fade(th.text, 0.32));
        return;
    }
    let [light, dark, ink] = metal(level);
    // kurdele
    for s in [-1.0f32, 1.0] {
        let x = c.x + s * r * 0.36;
        let pts = vec![
            pos2(x - r * 0.3, c.y + r * 0.55),
            pos2(x + r * 0.3, c.y + r * 0.55),
            pos2(x + r * 0.3 + s * r * 0.1, c.y + r * 1.42),
            pos2(x + s * r * 0.1, c.y + r * 1.24),
            pos2(x - r * 0.3 + s * r * 0.1, c.y + r * 1.42),
        ];
        let color = theme::mix(dark, th.accent, if s < 0.0 { 0.55 } else { 0.75 });
        // içbükey: iki parça
        p.add(Shape::convex_polygon(
            vec![pts[0], pts[1], pts[2], pts[3]],
            color,
            Stroke::NONE,
        ));
        p.add(Shape::convex_polygon(
            vec![pts[0], pts[3], pts[4]],
            color,
            Stroke::NONE,
        ));
    }
    p.circle_filled(c + vec2(0.0, r * 0.07), r * 1.03, Color32::from_black_alpha(50));
    let lit = |d: Vec2| (0.5 - (d.x + d.y) * 0.35).clamp(0.0, 1.0);
    wavy(p, c, r * 0.96, r * 0.045, |d| theme::mix(dark, light, lit(d)));
    // iç disk: ışık ters yönden, kabartma gibi
    wavy(p, c, r * 0.79, 0.0, |d| {
        theme::mix(dark, light, 0.25 + 0.6 * (1.0 - lit(d)))
    });
    wavy(p, c, r * 0.74, 0.0, |d| {
        theme::mix(light, dark, 0.18 + 0.42 * (1.0 - lit(d)))
    });
    let sign = Rect::from_center_size(c, vec2(r, r) * 0.78);
    icons::paint(
        p,
        icon,
        sign.translate(vec2(0.0, r * 0.03)),
        theme::fade(Color32::WHITE, 0.45),
    );
    icons::paint(p, icon, sign, ink);
    if let Some(k) = shine.filter(|k| (0.0..=1.0).contains(k)) {
        // diskin içinde kalan eğik bir ışık şeridi
        let x = c.x + r * (-1.5 + 3.0 * k);
        let mut m = Mesh::default();
        const N: u32 = 24;
        for i in 0..=N {
            let y = -0.9 + 1.8 * i as f32 / N as f32;
            let half = (0.81 - y * y).max(0.0).sqrt() * r;
            let mid = x - c.x - y * r * 0.45;
            for (w, a) in [(-0.22f32, 0u8), (0.0, 130), (0.22, 0)] {
                let at = (mid + w * r).clamp(-half, half);
                m.colored_vertex(c + vec2(at, y * r), theme::film(Color32::WHITE, a));
            }
            if i > 0 {
                let b = i * 3;
                for k in 0..2 {
                    m.add_triangle(b - 3 + k, b - 2 + k, b + k);
                    m.add_triangle(b - 2 + k, b + 1 + k, b + k);
                }
            }
        }
        p.add(Shape::mesh(m));
    }
}

/// Halka biçiminde ilerleme
fn arc(p: &egui::Painter, c: Pos2, r: f32, f: f32, s: Stroke) {
    let n = (64.0 * f).ceil().max(2.0) as usize;
    let pts = (0..=n).map(|i| c + Vec2::angled(-PI / 2.0 + TAU * f * i as f32 / n as f32) * r);
    p.add(Shape::line(pts.collect(), s));
}

impl App {
    /// Anıları ve rozetleri arka planda yeniden hesapla; `listened`: yeni bir dinleme bitti, rozet kutlanabilir
    pub(super) fn story_refresh(&self, listened: bool) {
        let (quiz, line) = (self.settings.quiz_best as u64, self.settings.line_best as u64);
        self.spawn(move || {
            let (plays, now, tz) = (stats::load(), now_unix(), stats::local_offset());
            Msg::Story {
                mem: memories::gather(&plays, now, tz),
                badges: badges::compute(&plays, tz, quiz, line),
                heard: stats::heard(&plays),
                listened,
            }
        });
    }

    pub(super) fn story_ready(&mut self, mem: Memories, badges: Vec<Badge>, listened: bool) {
        if listened {
            let old = Seen::load();
            let first = old.is_none();
            let mut seen = old.unwrap_or_default();
            let mut new = seen.fresh(&badges);
            if first || !new.is_empty() {
                seen.save();
            }
            // en yükseği göster, ötekiler sayfada
            new.sort_by_key(|b| b.level);
            if let Some(b) = new.pop().filter(|_| self.settings.badges) {
                self.story.pop = Some((b, new.len(), Instant::now()));
            }
        }
        self.story.data = Some(Rc::new(Data { mem, badges }));
    }

    pub(super) fn open_story(&mut self) {
        self.story_refresh(false);
        self.navigate(Page::simple(View::Story));
    }

    /// Ana sayfa için günün anısı: en eskisi en değerlisi
    pub(super) fn memory_of_day(&self) -> Option<(String, String)> {
        let d = self.story.data.as_ref()?;
        let t = d.mem.days.last()?;
        let s = t.songs.first()?;
        let text = tf!(
            "{} şarkı dinlemiştin, en çok “{}”",
            "You played {} songs, mostly “{}”",
            t.songs.len(),
            s.title
        );
        Some((when_name(t.when), text))
    }

    /// Kayıttaki şarkıları getirip çal
    fn play_songs(&mut self, songs: &[Song], name: String) {
        if self.story.busy {
            return;
        }
        let ids: Vec<u64> = songs.iter().take(MANY).map(|s| s.id).collect();
        self.story.busy = true;
        let sc = self.sc.clone();
        self.spawn(move || Msg::PlayMany(name, sc.tracks_by_ids(&ids)));
    }

    pub(super) fn play_many(&mut self, name: String, res: crate::sc::Res<Vec<crate::sc::Track>>) {
        self.story.busy = false;
        match res {
            Ok(v) if v.iter().any(|t| self.can_play(t)) => {
                let i = v.iter().position(|t| self.can_play(t)).unwrap_or(0);
                self.play_list_from(v, i, Some(Origin::named(name)));
            }
            Ok(_) => self.notify(
                t!(
                    "Bu şarkılar artık SoundCloud'da yok",
                    "These songs are no longer on SoundCloud"
                ),
                true,
            ),
            Err(e) => self.notify(e, true),
        }
    }

    pub(super) fn story_page(&mut self, ui: &mut egui::Ui, acts: &mut Vec<Act>) {
        let p = theme::p();
        let data = self.story.data.clone();
        let sa = self.page_scroll("story");
        let out = sa.show(ui, |ui| {
            ui.set_width(ui.available_width() - theme::SCROLL_GUTTER);
            ui.add_space(24.0);
            widgets::hrow(ui, 40.0, |ui| {
                let title = t!("Anıların", "Your memories");
                ui.label(RichText::new(title).font(theme::bold(28.0)).color(p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if widgets::pill(ui, t!("Yılın özeti", "Year in review"), false).clicked() {
                        self.open_fun(Fun::Recap);
                    }
                    if widgets::pill(ui, t!("İstatistikler", "Stats"), false).clicked() {
                        self.open_fun(Fun::Stats);
                    }
                    if self.story.busy {
                        ui.spinner();
                    }
                });
            });
            let sub = t!(
                "RustCloud'da dinlediklerinden; hepsi yalnızca bu bilgisayarda.",
                "From what you played in RustCloud; it all stays on this computer."
            );
            ui.label(RichText::new(sub).size(13.5).color(p.secondary));
            ui.add_space(22.0);
            let Some(d) = data else {
                ui.vertical_centered(|ui| ui.spinner());
                return;
            };
            if d.mem.is_empty() {
                let text = t!(
                    "Henüz anı yok. Birkaç gün müzik dinle; “geçen hafta bugün” burada belirsin.",
                    "No memories yet. Listen for a few days and “a week ago today” will show up here."
                );
                ui.label(RichText::new(text).size(15.0).color(p.secondary));
                ui.add_space(26.0);
            }
            if !d.mem.days.is_empty() {
                let (_, m, day) = civil((now_unix() + stats::local_offset()).div_euclid(86_400));
                let title = tf!("Bugün {}", "Today, {}", date_text(m, day));
                self.section_head(ui, &title, None);
                self.then_cards(ui, &d.mem.days);
                ui.add_space(22.0);
            }
            if !d.mem.moments.is_empty() {
                self.section_head(ui, t!("İlkler", "Firsts"), None);
                self.moment_cards(ui, &d.mem.moments, acts);
                ui.add_space(20.0);
            }
            self.notes_shelf(ui, acts);
            if !d.mem.lost.is_empty() {
                let title = t!("Bir ara takılmıştın", "You had these on repeat once");
                if self.section_head(ui, title, Some(t!("Hepsini çal", "Play all"))) {
                    self.play_songs(&d.mem.lost, title.to_owned());
                }
                self.lost_cards(ui, &d.mem.lost, acts);
                ui.add_space(4.0);
            }
            let won = d.badges.iter().filter(|b| b.level > 0).count();
            let title = tf!("Rozetlerin · {}/{}", "Badges · {}/{}", won, d.badges.len());
            self.section_head(ui, &title, None);
            badge_grid(ui, &d.badges);
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
    }

    /// "Geçen ay bugün" kartları
    fn then_cards(&mut self, ui: &mut egui::Ui, list: &[Then]) {
        let w = ui.available_width();
        let (gap, h) = (16.0, 168.0);
        let cols = if w > 820.0 && list.len() > 1 { 2 } else { 1 };
        let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let rows = list.len().div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (h + gap) - gap), Sense::hover());
        for (i, t) in list.iter().enumerate() {
            let at = vec2((i % cols) as f32 * (cw + gap), (i / cols) as f32 * (h + gap));
            self.then_card(ui, Rect::from_min_size(area.min + at, vec2(cw, h)), t);
        }
    }

    fn then_card(&mut self, ui: &mut egui::Ui, r: Rect, t: &Then) {
        let resp = ui
            .interact(r, ui.id().with(("then", t.day)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("O günü çal", "Play that day"));
        let arts: Vec<&str> = t.songs.iter().filter_map(|s| s.art.as_deref()).take(3).collect();
        let tint = arts
            .first()
            .and_then(|u| self.art_tint(u))
            .unwrap_or_else(|| widgets::placeholder(t.day as u64 * 7919));
        let rad = theme::r(4.0, 18.0);
        let (a, b) = (theme::darken(tint, 0.8), theme::darken(tint, 0.34));
        widgets::shaded(ui.painter(), r, rad, |x, y| {
            theme::mix(a, b, (x * 0.7 + y * 0.3).min(1.0))
        });
        if resp.hovered() {
            ui.painter().rect_filled(r, rad, theme::film(Color32::WHITE, 14));
        }
        // fotoğraf yığını gibi kapaklar
        let open = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.18);
        let clip = ui.painter().with_clip_rect(r);
        let side = 104.0;
        let mid = pos2(r.left() + 84.0, r.center().y);
        for (k, angle) in [(2usize, 0.16f32), (1, -0.12), (0, 0.02)] {
            if k > 0 && arts.len() <= k {
                continue;
            }
            let tex = arts.get(k).and_then(|u| self.art_tex(u));
            let spread = angle * (1.0 + 0.7 * open);
            let c = mid + vec2(angle * 90.0 * (0.6 + 0.5 * open), 0.0);
            let frame = Rect::from_center_size(c, vec2(side + 10.0, side + 10.0));
            widgets::tilted(
                &clip,
                frame.translate(vec2(0.0, 3.0)),
                5.0,
                None,
                Color32::from_black_alpha(70),
                frame.center_bottom(),
                spread,
            );
            widgets::tilted(
                &clip,
                frame,
                4.0,
                None,
                Color32::from_gray(246),
                frame.center_bottom(),
                spread,
            );
            let tint = match tex {
                Some(_) => Color32::WHITE,
                None => widgets::placeholder(t.songs.get(k).map_or(3, |s| s.id)),
            };
            widgets::tilted(
                &clip,
                frame.shrink(5.0),
                1.0,
                tex,
                tint,
                frame.center_bottom(),
                spread,
            );
        }
        let x = r.left() + 182.0;
        let tw = r.right() - x - 66.0;
        let white = Color32::WHITE;
        let soft = theme::film(Color32::WHITE, 205);
        let mut y = r.top() + 26.0;
        let mut put = |text: &str, font: egui::FontId, c: Color32, step: f32| {
            ui.painter()
                .galley(pos2(x, y), one_line(ui, text, font, c, tw), c);
            y += step;
        };
        put(&when_name(t.when), theme::bold(19.0), white, 27.0);
        let (yr, m, d) = civil(t.day);
        let date = format!("{} {yr}, {}", date_text(m, d), weekday(t.day));
        put(&date, theme::regular(13.0), soft, 30.0);
        let line = tf!("{} dinleme · {}", "{} plays · {}", t.plays, hours_text(t.ms));
        put(&line, theme::regular(13.0), soft, 22.0);
        if let Some(s) = t.songs.first() {
            put(&s.title, theme::bold(14.0), white, 19.0);
            put(&s.artist, theme::regular(12.5), soft, 0.0);
        }
        let c = pos2(r.right() - 38.0, r.center().y);
        ui.painter().circle_filled(c, 21.0 + open * 1.5, white);
        let sign = Rect::from_center_size(c + vec2(2.0, 0.0), vec2(14.0, 16.0));
        icons::paint(ui.painter(), Icon::Play, sign, Color32::from_gray(22));
        if resp.clicked() {
            self.play_songs(&t.songs, when_name(t.when));
        }
    }

    /// Hafifçe eğik fotoğraflar
    fn moment_cards(&mut self, ui: &mut egui::Ui, list: &[Moment], acts: &mut Vec<Act>) {
        const TILT: [f32; 4] = [-0.035, 0.028, -0.02, 0.04];
        self.carousel(ui, "moments", vec2(188.0, 262.0), list.len(), |s, ui, r, i| {
            let m = &list[i];
            let card = r.shrink2(vec2(5.0, 8.0));
            let resp = ui
                .interact(card, ui.id().with(("moment", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let k = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.16);
            let card = card.expand(2.0 * k).translate(vec2(0.0, -3.0 * k));
            let angle = TILT[i % TILT.len()] * (1.0 - k);
            let pivot = card.center();
            let q = ui.painter().clone();
            for (d, a) in [(7.0, 26u8), (4.0, 34), (2.0, 40)] {
                widgets::tilted(
                    &q,
                    card.translate(vec2(0.0, d)),
                    6.0,
                    None,
                    Color32::from_black_alpha(a),
                    pivot,
                    angle,
                );
            }
            let paper = Color32::from_rgb(250, 248, 243);
            widgets::tilted(&q, card, 5.0, None, paper, pivot, angle);
            let photo = Rect::from_min_size(
                card.min + vec2(11.0, 11.0),
                vec2(card.width() - 22.0, card.width() - 22.0),
            );
            let tex = m.song.art.as_deref().and_then(|u| s.art_tex(u));
            let tint = match tex {
                Some(_) => Color32::WHITE,
                None => widgets::placeholder(m.song.id),
            };
            widgets::tilted(&q, photo, 2.0, tex, tint, pivot, angle);
            let (ink, soft) = (Color32::from_rgb(38, 34, 32), Color32::from_rgb(112, 104, 98));
            let (_, mo, d) = civil(m.at.div_euclid(86_400));
            let clock = format!("{:02}:{:02}", m.at.rem_euclid(86_400) / 3600, m.at / 60 % 60);
            let when = match m.what {
                What::Met(n) => tf!("{} · {} kez", "{} · {} plays", date_text(mo, d), n),
                _ => format!("{}, {clock}", date_text(mo, d)),
            };
            let mut y = photo.bottom() + 9.0;
            for (text, font, c, step) in [
                (what_name(m.what), theme::bold(13.0), ink, 19.0),
                (m.song.title.clone(), theme::regular(12.5), ink, 17.0),
                (when, theme::regular(11.5), soft, 0.0),
            ] {
                let g = one_line(ui, &text, font, c, photo.width());
                turned(&q, pos2(photo.left() + 1.0, y), g, pivot, angle, c);
                y += step;
            }
            let tip = format!("{} — {}", m.song.artist, m.song.title);
            if resp.on_hover_text(tip).clicked() {
                acts.push(Act::PlayId(m.song.id));
            }
        });
    }

    fn lost_cards(&mut self, ui: &mut egui::Ui, list: &[Song], acts: &mut Vec<Act>) {
        let p = theme::p();
        self.carousel(ui, "lost", vec2(150.0, 200.0), list.len(), |s, ui, r, i| {
            let x = &list[i];
            let art = Rect::from_min_size(r.min, vec2(r.width(), r.width()));
            let resp = ui
                .interact(r, ui.id().with(("lost", x.id)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let tex = x.art.as_deref().and_then(|u| s.art_tex(u));
            widgets::art(ui, art, tex, x.id, 2.0, false);
            if resp.hovered() {
                let rad = widgets::art_radius(art, 2.0);
                ui.painter().rect_filled(art, rad, Color32::from_black_alpha(90));
                ui.painter().circle_filled(art.center(), 22.0, p.accent);
                let sign = Rect::from_center_size(art.center() + vec2(2.0, 0.0), vec2(14.0, 16.0));
                icons::paint(ui.painter(), Icon::Play, sign, p.on_accent);
            }
            let g = one_line(ui, &x.title, theme::bold(13.5), p.text, r.width());
            ui.painter().galley(pos2(r.left(), art.bottom() + 8.0), g, p.text);
            let text = tf!("{} kez · {}", "{}× · {}", x.plays, x.artist);
            let g = one_line(ui, &text, theme::regular(12.5), p.secondary, r.width());
            ui.painter()
                .galley(pos2(r.left(), art.bottom() + 27.0), g, p.secondary);
            let (_, m, d) = civil(x.last);
            let tip = tf!("Son dinleyişin: {}", "Last played: {}", date_text(m, d));
            if resp.on_hover_text(tip).clicked() {
                acts.push(Act::PlayId(x.id));
            }
        });
    }

    /// Yeni rozet: pencerenin üstünden iner, bir süre durur
    pub(super) fn badge_pop(&mut self, ctx: &egui::Context) {
        let Some((b, more, at)) = &self.story.pop else {
            return;
        };
        let (b, more, t) = (b.clone(), *more, at.elapsed().as_secs_f32());
        if t > POP || self.mini || self.karaoke.is_some() {
            self.story.pop = None;
            return;
        }
        let p = theme::p();
        let ease = |x: f32| 1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3);
        let k = ease(t / 0.45) * ease((POP - t) / 0.35);
        let screen = ctx.screen_rect();
        let size = vec2(370.0, 96.0);
        let x = screen.center().x - size.x / 2.0;
        let y = screen.top() + 58.0 - (1.0 - k) * 30.0;
        let (mut open, mut close) = (false, false);
        egui::Area::new(egui::Id::new("badge_pop"))
            .fixed_pos(pos2(x, y))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.multiply_opacity(k);
                let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                let rad = theme::r(8.0, 20.0);
                widgets::shadow(ui.painter(), r, rad, 30.0, 130);
                let [light, dark, _] = metal(b.level);
                let base = p.popup;
                widgets::shaded(ui.painter(), r, rad, |x, _| {
                    theme::mix(theme::mix(base, dark, 0.34), base, (x * 1.7).min(1.0))
                });
                ui.painter()
                    .rect_stroke(r, rad, Stroke::new(1.0_f32, theme::fade(light, 0.35)));
                let c = pos2(r.left() + 54.0, r.center().y - 6.0);
                // madalya zıplayarak gelir
                let b_t = ((t - 0.2) / 0.5).clamp(0.0, 1.0);
                let bounce = 1.0 + (1.0 - b_t) * (b_t * 9.0).sin() * 0.35;
                let size = 30.0 * ease(b_t * 1.6) * bounce;
                if size > 1.0 {
                    medal(
                        ui.painter(),
                        c,
                        size,
                        badge_icon(b.kind),
                        b.level,
                        Some((t - 0.9) / 0.8),
                    );
                }
                let x = r.left() + 104.0;
                let w = r.right() - x - 18.0;
                let head = tf!("{} · {}", "{} · {}", badge_name(b.kind), level_name(b.level));
                let text = format!(
                    "{}: {}",
                    badge_about(b.kind),
                    amount(b.kind, b.kind.steps()[b.level - 1])
                );
                let top = match more {
                    0 => t!("Yeni rozet", "New badge").to_owned(),
                    n => tf!("{} yeni rozet", "{} new badges", n + 1),
                };
                for (dy, text, font, c) in [
                    (15.0, top, theme::bold(12.0), p.accent),
                    (33.0, head, theme::bold(17.0), p.text),
                    (59.0, text, theme::regular(12.5), p.secondary),
                ] {
                    let g = one_line(ui, &text, font, c, w);
                    ui.painter().galley(pos2(x, r.top() + dy), g, c);
                }
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                open = resp.clicked();
                close = resp.secondary_clicked();
            });
        if open {
            self.story.pop = None;
            self.open_story();
        } else if close {
            self.story.pop = None;
        } else if t < 2.0 || t > POP - 0.5 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

fn badge_grid(ui: &mut egui::Ui, list: &[Badge]) {
    let p = theme::p();
    let w = ui.available_width();
    let (gap, h) = (12.0, 216.0);
    let cols = ((w + gap) / (176.0 + gap)).floor().clamp(2.0, 6.0) as usize;
    let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
    let rows = list.len().div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (h + gap) - gap), Sense::hover());
    // kazanılanlar önce
    let mut order: Vec<&Badge> = list.iter().collect();
    order.sort_by_key(|b| b.level == 0);
    for (i, b) in order.into_iter().enumerate() {
        let at = vec2((i % cols) as f32 * (cw + gap), (i / cols) as f32 * (h + gap));
        let r = Rect::from_min_size(area.min + at, vec2(cw, h));
        if !ui.is_rect_visible(r) {
            continue;
        }
        let resp = ui.interact(r, ui.id().with(("badge", b.kind)), Sense::hover());
        let rad = theme::r(4.0, 16.0);
        ui.painter()
            .rect_filled(r, rad, if resp.hovered() { p.surface } else { p.card });
        let c = pos2(r.center().x, r.top() + 60.0);
        // üstüne gelince parlar
        let born = resp.id.with("t");
        let now = ui.input(|i| i.time);
        let since = ui.data_mut(|d| {
            if resp.hovered() {
                Some(now - *d.get_temp_mut_or_insert_with(born, || now))
            } else {
                d.remove::<f64>(born);
                None
            }
        });
        let shine = since.map(|s| s as f32 / 0.7);
        if shine.is_some_and(|k| k < 1.0) {
            ui.ctx().request_repaint();
        }
        medal(ui.painter(), c, 32.0, badge_icon(b.kind), b.level, shine);
        // sıradaki kademeye ne kadar kaldı
        let line = theme::fade(p.text, 0.1);
        ui.painter().circle_stroke(c, 43.0, Stroke::new(3.0_f32, line));
        if b.progress() > 0.01 {
            let color = match b.level {
                0 => p.accent,
                n => theme::mix(metal(n)[0], metal(n)[1], 0.35),
            };
            arc(ui.painter(), c, 43.0, b.progress(), Stroke::new(3.0_f32, color));
        }
        let mid = |y: f32, text: &str, font: egui::FontId, c: Color32| {
            let g = one_line(ui, text, font, c, cw - 20.0);
            ui.painter()
                .galley(pos2(r.center().x - g.size().x / 2.0, r.top() + y), g, c);
        };
        let tc = if b.level > 0 { p.text } else { p.secondary };
        mid(122.0, badge_name(b.kind), theme::bold(14.5), tc);
        let level = match b.level {
            0 => t!("Henüz değil", "Not yet").to_owned(),
            n => level_name(n).to_owned(),
        };
        mid(143.0, &level, theme::regular(12.5), p.secondary);
        let have = match b.next() {
            Some(n) => format!("{} / {}", amount(b.kind, b.have), amount(b.kind, n)),
            None => amount(b.kind, b.have),
        };
        mid(165.0, &have, theme::bold(12.5), tc);
        mid(184.0, badge_about(b.kind), theme::regular(11.5), p.faint);
        if resp.hovered() {
            let mut tip = badge_about(b.kind).to_owned();
            if !b.who.is_empty() {
                tip += &format!("\n{}", b.who);
            }
            if let Some(d) = b.when.filter(|_| b.level > 0) {
                let (y, m, day) = civil(d);
                tip += &format!("\n{}: {} {y}", level_name(b.level), date_text(m, day));
            }
            resp.on_hover_text_at_pointer(tip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_years() {
        for (y, t) in [
            (2026, "2026'nın"),
            (2027, "2027'nin"),
            (2028, "2028'in"),
            (2029, "2029'un"),
            (2030, "2030'un"),
            (2031, "2031'in"),
            (2033, "2033'ün"),
            (2040, "2040'ın"),
            (2050, "2050'nin"),
        ] {
            assert_eq!(year_of(y), t);
        }
    }

    #[test]
    fn days_of_the_week() {
        let day = |iso: &str| crate::util::iso_to_unix(&format!("{iso}T00:00:00Z")).unwrap() / 86_400;
        assert_eq!(weekday(day("2027-01-01")), "Cuma");
        assert_eq!(weekday(day("2026-12-28")), "Pazartesi");
    }
}
