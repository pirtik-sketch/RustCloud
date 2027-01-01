//! Rust, app/explore.rs, Keşfet sayfası — oyunlar, anılar, odak ve parti tek yerde; ana sayfada küçük bir satırı var

use super::calm::CalmTab;
use super::pages::Act;
use super::widgets::{self, one_line};
use super::{App, Page, View};
use crate::icons::{self, Icon};
use crate::sc::Track;
use crate::theme;
use crate::winext;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Response, RichText, Sense};

/// Karttan açılan yer
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Fun {
    Swipe,
    Quiz,
    Line,
    Race,
    Stats,
    Story,
    Recap,
    Phone,
    Party,
    Jam,
    Alarm,
    Focus,
    Sleep,
    Scene,
    Hear,
    Find,
}

struct Tile {
    go: Fun,
    icon: Icon,
    title: String,
    text: String,
    colors: [u32; 2],
}

fn tile(go: Fun, icon: Icon, title: &str, text: impl Into<String>, colors: [u32; 2]) -> Tile {
    Tile {
        go,
        icon,
        title: title.to_owned(),
        text: text.into(),
        colors,
    }
}

impl App {
    pub(super) fn open_explore(&mut self) {
        self.navigate(Page::simple(View::Explore));
    }

    pub(super) fn open_fun(&mut self, f: Fun) {
        match f {
            Fun::Swipe => self.open_swipe(),
            Fun::Quiz => self.open_quiz(),
            Fun::Line => self.open_line_game(),
            Fun::Race => self.open_race(),
            Fun::Stats => self.open_stats(),
            Fun::Story => self.open_story(),
            Fun::Recap => self.open_recap(None),
            Fun::Phone => self.open_phone(0),
            Fun::Party => self.open_phone(1),
            Fun::Jam => self.jam.open = true,
            Fun::Alarm => self.waker.open = true,
            Fun::Focus => self.open_calm(CalmTab::Focus),
            Fun::Sleep => self.open_calm(CalmTab::Sleep),
            Fun::Scene => self.open_scene(false),
            Fun::Hear => self.open_ears(),
            Fun::Find => self.toggle_finder(Default::default()),
        }
    }

    fn quiz_tile(&self) -> Tile {
        let text = match self.quiz_record(super::quiz::Kind::Name) {
            0 => t!(
                "Bir saniyesinden bil bakalım hangi şarkı",
                "Name the song from one second of it"
            )
            .to_owned(),
            n => tf!("Rekorun {} puan", "Your best is {} points", n),
        };
        let title = t!("Şarkı bilmece", "Name that song");
        tile(Fun::Quiz, Icon::Quiz, title, text, [0x6a3de8, 0xb14be0])
    }

    /// Ana sayfadaki satır
    pub(super) fn explore_row(&mut self, ui: &mut egui::Ui) {
        if !self.settings.home_fun {
            return;
        }
        let head = t!("Bugün ne yapalım?", "What shall we do today?");
        if self.section_head(ui, head, Some(t!("Hepsi", "All of it"))) {
            self.open_explore();
        }
        let swipe = tile(
            Fun::Swipe,
            Icon::Sparkle,
            t!("Kaydırarak keşfet", "Swipe to discover"),
            t!(
                "Yeni şarkıların en güzel 15 saniyesi",
                "The best 15 seconds of new songs"
            ),
            [0xff5a1f, 0xff2d78],
        );
        // günün anısı varsa o, yoksa istatistikler
        let more = match self.memory_of_day() {
            Some((when, text)) => tile(Fun::Story, Icon::Calendar, &when, text, [0x0f8b8d, 0x1fb57a]),
            None => tile(
                Fun::Stats,
                Icon::Viz,
                t!("İstatistiklerin", "Your stats"),
                t!("En çok kimi dinledin", "Who you listen to most"),
                [0x0f8b8d, 0x1fb57a],
            ),
        };
        let quiz = self.quiz_tile();
        self.tiles(ui, vec![swipe, quiz, more], 92.0, true);
        ui.add_space(14.0);
    }

    /// Kartları satıra sığdığı kadar yan yana diz; `one`: yalnızca bir satır
    fn tiles(&mut self, ui: &mut egui::Ui, mut list: Vec<Tile>, h: f32, one: bool) {
        let w = ui.available_width();
        let gap = 12.0;
        let cols = ((w + gap) / (236.0 + gap)).floor().clamp(1.0, 4.0) as usize;
        let cols = cols.min(list.len().max(1));
        if one {
            list.truncate(cols);
        }
        let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let rows = list.len().div_ceil(cols);
        let (area, _) = ui.allocate_exact_size(vec2(w, rows as f32 * (h + gap) - gap), Sense::hover());
        for (i, t) in list.iter().enumerate() {
            let at = vec2((i % cols) as f32 * (cw + gap), (i / cols) as f32 * (h + gap));
            let r = Rect::from_min_size(area.min + at, vec2(cw, h));
            if draw_tile(ui, r, t).clicked() {
                self.open_fun(t.go);
            }
        }
        ui.add_space(8.0);
    }

    pub(super) fn explore_page(&mut self, ui: &mut egui::Ui, _acts: &mut Vec<Act>) {
        let p = theme::p();
        let sa = self.page_scroll("explore");
        let out = sa.show(ui, |ui| {
            ui.set_width(ui.available_width() - theme::SCROLL_GUTTER);
            ui.add_space(26.0);
            ui.label(
                RichText::new(t!("Keşfet", "Discover"))
                    .font(theme::bold(28.0))
                    .color(p.text),
            );
            ui.label(
                RichText::new(t!(
                    "Yeni şarkılar, oyunlar ve sana özel köşeler",
                    "New songs, games and corners made for you"
                ))
                .size(14.0)
                .color(p.secondary),
            );
            ui.add_space(16.0);
            self.swipe_hero(ui);
            ui.add_space(24.0);

            self.section_head(ui, t!("Şarkı bul", "Find a song"), None);
            let hear = tile(
                Fun::Hear,
                Icon::Hear,
                t!("Bu çalan ne?", "What's playing?"),
                t!(
                    "Videoda ya da oyunda çalan şarkıyı bulur",
                    "Names the song in a video or a game"
                ),
                [0x1444be, 0x7028c8],
            );
            let find = tile(
                Fun::Find,
                Icon::Search,
                t!("Her yerden ara", "Search from anywhere"),
                match winext::SUPPORTED {
                    true => tf!(
                        "Oyundayken bile: {}",
                        "Even in a game: {}",
                        winext::hotkey_name(self.settings.hotkey_base, "F")
                    ),
                    false => t!(
                        "Küçük arama kutusu, hep üstte",
                        "A small search box, always on top"
                    )
                    .to_owned(),
                },
                [0x334155, 0x0f766e],
            );
            self.tiles(ui, vec![hear, find], 118.0, false);
            ui.add_space(16.0);

            self.section_head(ui, t!("Oyunlar", "Games"), None);
            let quiz = self.quiz_tile();
            let line = tile(
                Fun::Line,
                Icon::Lyrics,
                t!("Sözü tamamla", "Finish the lyric"),
                t!(
                    "Şarkı susar, devamını sen bulursun",
                    "The song stops, you find the next line"
                ),
                [0x0e7490, 0x22c1a4],
            );
            let race = tile(
                Fun::Race,
                Icon::People,
                t!("Telefonlarla yarış", "Race on phones"),
                t!(
                    "Herkes kendi telefonundan cevaplar",
                    "Everyone answers on their own phone"
                ),
                [0xdb2777, 0xf97316],
            );
            self.tiles(ui, vec![quiz, line, race], 118.0, false);
            ui.add_space(16.0);

            self.section_head(ui, t!("Senin hikâyen", "Your story"), None);
            let stats = tile(
                Fun::Stats,
                Icon::Viz,
                t!("İstatistiklerin", "Your stats"),
                t!(
                    "Ne kadar, kimi, hangi saatlerde",
                    "How much, who, and at what hours"
                ),
                [0x0f8b8d, 0x1fb57a],
            );
            let recap = tile(
                Fun::Recap,
                Icon::Sparkle,
                t!("Yılın özeti", "Year in review"),
                t!(
                    "En çok dinlediklerin, resim olarak",
                    "Your top songs, as a picture"
                ),
                [0xc2410c, 0xf59e0b],
            );
            let won = self
                .story
                .data
                .as_ref()
                .map_or(0, |d| d.badges.iter().filter(|b| b.level > 0).count());
            let text = match won {
                0 => t!(
                    "Geçen ay bugün, ilkler, rozetler",
                    "A month ago today, firsts, badges"
                )
                .to_owned(),
                n => tf!(
                    "Geçen ay bugün, ilkler ve {} rozet",
                    "A month ago today, firsts and {} badges",
                    n
                ),
            };
            let title = t!("Anıların", "Your memories");
            let story = tile(Fun::Story, Icon::Calendar, title, text, [0x7c3aed, 0xdb2777]);
            self.tiles(ui, vec![story, stats, recap], 118.0, false);
            ui.add_space(16.0);

            self.section_head(ui, t!("Birlikte", "Together"), None);
            let party = tile(
                Fun::Party,
                Icon::People,
                t!("Parti modu", "Party mode"),
                t!(
                    "Misafirler telefonlarından şarkı ekler",
                    "Guests add songs from their phones"
                ),
                [0xbe185d, 0x7c3aed],
            );
            let phone = tile(
                Fun::Phone,
                Icon::Phone,
                t!("Telefondan kumanda", "Phone remote"),
                t!(
                    "Karekodu okut, koltuktan yönet",
                    "Scan the code, run it from the couch"
                ),
                [0x1d4ed8, 0x0ea5e9],
            );
            let jam = tile(
                Fun::Jam,
                Icon::Radio,
                t!("Birlikte dinle", "Listen together"),
                t!("Aynı anda aynı şarkı", "The same song at the same moment"),
                [0x047857, 0x65a30d],
            );
            self.tiles(ui, vec![party, phone, jam], 118.0, false);
            ui.add_space(16.0);

            self.section_head(ui, t!("Kendine zaman", "Time for yourself"), None);
            let alarm = tile(
                Fun::Alarm,
                Icon::Alarm,
                t!("Müzikle uyan", "Wake up to music"),
                t!(
                    "Listen yavaşça yükselerek uyandırır",
                    "Your playlist fades in to wake you"
                ),
                [0xd97706, 0xf43f5e],
            );
            let focus = tile(
                Fun::Focus,
                Icon::Clock,
                t!("Odaklan", "Focus"),
                t!(
                    "Çalışma ve mola turları, müziğinle birlikte",
                    "Work and break rounds along with your music"
                ),
                [0xea580c, 0xdc2626],
            );
            let sleep = tile(
                Fun::Sleep,
                Icon::Moon,
                t!("Uykuya dal", "Fall asleep"),
                t!(
                    "Müzik yavaşça kısılır, ekran kararır",
                    "The music fades and the screen dims"
                ),
                [0x1e1b4b, 0x6d28d9],
            );
            let scene = tile(
                Fun::Scene,
                Icon::Picture,
                t!("Sahne", "Scene"),
                t!(
                    "Saat, kapak ve sözler bütün ekranda",
                    "Clock, cover and lyrics over the whole screen"
                ),
                [0x0f766e, 0x1d4ed8],
            );
            self.tiles(ui, vec![focus, sleep, alarm, scene], 118.0, false);
            ui.add_space(30.0);
        });
        self.page.scroll = out.state.offset.y;
    }

    /// En üstteki geniş kart: sağında yelpaze gibi duran kapaklar
    fn swipe_hero(&mut self, ui: &mut egui::Ui) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 186.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let rad = theme::r(4.0, 20.0);
        let [a, b] = [0xff5a1f, 0xff2d78].map(theme::from_u32);
        widgets::shaded(ui.painter(), r, rad, |x, y| {
            theme::mix(a, b, (x * 0.8 + y * 0.2).min(1.0))
        });
        if resp.hovered() {
            ui.painter().rect_filled(r, rad, theme::film(Color32::WHITE, 14));
        }
        let covers: Vec<Track> = self
            .home_related
            .iter()
            .chain(&self.history)
            .filter(|t| t.artwork_url.is_some())
            .take(3)
            .cloned()
            .collect();
        let fan = [(-0.24_f32, -58.0_f32), (0.0, 0.0), (0.24, 58.0)];
        if r.width() > 620.0 {
            let clip = ui.painter().with_clip_rect(r);
            for (k, (angle, x)) in fan.into_iter().enumerate().take(3) {
                let side = 124.0;
                let c = pos2(r.right() - 190.0 + x, r.center().y + 6.0 + x.abs() * 0.1);
                let at = Rect::from_center_size(c, vec2(side, side));
                let t = covers.get(k);
                let tex = t
                    .and_then(|t| t.art_url("t300x300"))
                    .and_then(|u| self.art_tex(&u));
                let tint = match tex {
                    Some(_) => Color32::WHITE,
                    None => theme::mix(b, Color32::WHITE, 0.25 + 0.15 * k as f32),
                };
                widgets::tilted(
                    &clip,
                    at.translate(vec2(0.0, 4.0)),
                    16.0,
                    None,
                    Color32::from_black_alpha(60),
                    at.center_bottom(),
                    angle,
                );
                widgets::tilted(&clip, at, 16.0, tex, tint, at.center_bottom(), angle);
            }
        }
        let w = r.width() - if r.width() > 620.0 { 420.0 } else { 56.0 };
        let x = r.left() + 28.0;
        let title = t!("Kaydırarak keşfet", "Swipe to discover");
        let g = one_line(ui, title, theme::bold(26.0), Color32::WHITE, w);
        ui.painter().galley(pos2(x, r.top() + 30.0), g, Color32::WHITE);
        let text = t!(
            "Sana yakışan şarkıların en güzel 15 saniyesi arka arkaya çalar. Sağa kaydır beğen, sola kaydır geç.",
            "The best 15 seconds of songs that suit you, one after another. Swipe right to like, left to skip."
        );
        let soft = theme::film(Color32::WHITE, 225);
        let g = ui
            .painter()
            .layout(text.to_owned(), theme::regular(14.5), soft, w.min(420.0));
        ui.painter().galley(pos2(x, r.top() + 66.0), g, soft);
        let pill = Rect::from_min_size(pos2(x, r.bottom() - 54.0), vec2(112.0, 34.0));
        ui.painter().rect_filled(pill, 17.0, Color32::WHITE);
        ui.painter().text(
            pill.center(),
            Align2::CENTER_CENTER,
            t!("Başla", "Start"),
            theme::bold(14.5),
            Color32::from_rgb(30, 20, 24),
        );
        if resp.clicked() {
            self.open_swipe();
        }
    }
}

fn draw_tile(ui: &mut egui::Ui, r: Rect, t: &Tile) -> Response {
    let resp = ui
        .interact(r, ui.id().with(("fun", t.title.as_str())), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let rad = theme::r(3.0, 16.0);
    let [a, b] = t.colors.map(theme::from_u32);
    widgets::shaded(ui.painter(), r, rad, |x, y| theme::mix(a, b, x * 0.6 + y * 0.4));
    if resp.hovered() {
        ui.painter().rect_filled(r, rad, theme::film(Color32::WHITE, 20));
    }
    // köşede büyük, soluk simge
    let big = Rect::from_center_size(r.right_bottom() - vec2(38.0, 34.0), vec2(62.0, 62.0));
    let clip = ui.painter().with_clip_rect(r);
    // saydam değil, kartın o yerdeki renginden açık: çizgiler üst üste binince iz kalmaz
    let ink = theme::mix(theme::mix(a, b, 0.82), Color32::WHITE, 0.3);
    icons::paint(&clip, t.icon, big, ink);
    let w = r.width() - 34.0;
    let g = one_line(ui, &t.title, theme::bold(17.0), Color32::WHITE, w);
    ui.painter().galley(
        r.min + vec2(17.0, if r.height() < 100.0 { 22.0 } else { 20.0 }),
        g,
        Color32::WHITE,
    );
    let soft = theme::film(Color32::WHITE, 215);
    let g = ui
        .painter()
        .layout(t.text.clone(), theme::regular(13.0), soft, (w - 58.0).max(80.0));
    ui.painter().galley(
        r.min + vec2(17.0, if r.height() < 100.0 { 47.0 } else { 46.0 }),
        g,
        soft,
    );
    resp
}
