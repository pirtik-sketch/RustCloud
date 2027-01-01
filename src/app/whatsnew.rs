//! Rust, app/whatsnew.rs, güncellemeden sonra "neler yeni" — ana sayfada bir şerit, tıklayınca pencere;
//! her kart anlattığı yeri açar

use super::explore::Fun;
use super::now::NowTab;
use super::palette::Cmd;
use super::widgets::{self, Strip};
use super::{App, LibTab};
use crate::icons::{self, Icon};
use crate::theme;
use crate::util::version_newer;
use eframe::egui::{self, pos2, vec2, Align2, Id, Rect, Sense};

/// Aşağıdaki listenin anlattığı sürüm
const NEWS: &str = "0.13.0";
const CELL: egui::Vec2 = vec2(330.0, 74.0);

#[derive(Default)]
pub(super) struct WhatsNew {
    /// ana sayfadaki şerit
    ready: bool,
    pub(super) open: bool,
}

struct New {
    icon: Icon,
    name: &'static str,
    text: &'static str,
    /// tıklayınca
    go: Option<Cmd>,
}

fn list() -> Vec<New> {
    let new = |icon, name, text, go| New { icon, name, text, go };
    vec![
        new(
            Icon::Sparkle,
            t!("Kaydırarak keşfet", "Swipe to discover"),
            t!(
                "Yeni şarkıların en güzel 15 saniyesi; sağa kaydır beğen, sola kaydır geç",
                "The best 15 seconds of new songs; swipe right to like, left to pass"
            ),
            Some(Cmd::Fun(Fun::Swipe)),
        ),
        new(
            Icon::Hear,
            t!("Bu çalan ne?", "What's playing?"),
            t!(
                "Videoda ya da oyunda çalan şarkıyı dinler, adını bulur, SoundCloud'dan açar",
                "Listens to a video or a game, names the song and opens it on SoundCloud"
            ),
            Some(Cmd::Fun(Fun::Hear)),
        ),
        new(
            Icon::Search,
            t!("Her yerden ara", "Search from anywhere"),
            t!(
                "Oyundayken bile kısayolla açılan küçük arama kutusu",
                "A small search box that opens with a shortcut, even in a game"
            ),
            Some(Cmd::Fun(Fun::Find)),
        ),
        new(
            Icon::Quiz,
            t!("Bilmecede sen seç", "A quiz your way"),
            t!(
                "10'dan 50'ye kadar soru ya da sonsuz; önceki sorulara dön, yarıda bırakıp sürdür",
                "10 to 50 questions or endless; go back to earlier ones, pause and continue"
            ),
            Some(Cmd::Quiz),
        ),
        new(
            Icon::Lyrics,
            t!("Sözü tamamla", "Finish the lyric"),
            t!(
                "Şarkı bir satırdan önce susar, devamını sen bulursun",
                "The song stops before a line and you pick what comes next"
            ),
            Some(Cmd::Fun(Fun::Line)),
        ),
        new(
            Icon::People,
            t!("Telefonlarla yarış", "Race on phones"),
            t!(
                "Karekodu okutan herkes kendi telefonundan cevaplar",
                "Everyone who scans the code answers on their own phone"
            ),
            Some(Cmd::Fun(Fun::Race)),
        ),
        new(
            Icon::Trophy,
            t!("Anılar ve rozetler", "Memories and badges"),
            t!(
                "Geçen ay bugün ne dinliyordun, ilklerin ve kazandığın rozetler",
                "What you played a month ago today, your firsts, and the badges you earned"
            ),
            Some(Cmd::Fun(Fun::Story)),
        ),
        new(
            Icon::Mini,
            t!("Klasik deriler", "Classic skins"),
            t!(
                "Mini oynatıcı .wsz derileri giyer; dosyayı pencereye bırakman yeter",
                "The mini player wears .wsz skins; just drop a file on the window"
            ),
            Some(Cmd::Settings(t!("derisi", "player skin"))),
        ),
        new(
            Icon::Palette,
            t!("Dört yeni canlı tema", "Four new live themes"),
            t!(
                "Uzay, deniz altı, ateş böcekleri ve sonbahar",
                "Space, under the sea, fireflies and autumn"
            ),
            Some(Cmd::Settings("t")),
        ),
        new(
            Icon::Picture,
            t!("Paylaşım kartı", "Share card"),
            t!(
                "Çalan şarkıyı ya da sevdiğin bir söz satırını hikâye boyunda resme çevir",
                "Turn a song or a line you love into a story-sized picture"
            ),
            Some(Cmd::Share),
        ),
        new(
            Icon::Library,
            t!("Listeni kolayca düzenle", "Tidy playlists easily"),
            t!(
                "Ctrl ve Shift ile çok seç, sürükle, kopyala yapıştır, sırala, kopyaları bul",
                "Select many with Ctrl and Shift, drag, copy and paste, sort, find duplicates"
            ),
            Some(Cmd::Lib(LibTab::Local)),
        ),
        new(
            Icon::Refresh,
            t!("Kendini yenileyen liste", "Self-refreshing playlists"),
            t!(
                "“Bu ay en çok dinlediklerim” gibi bir kural yaz, liste kendisi güncellensin",
                "Write a rule like “most played this month” and the list keeps itself fresh"
            ),
            Some(Cmd::Rule),
        ),
        new(
            Icon::Repost,
            t!("Şarkının diğer hâlleri", "Other versions of a song"),
            t!(
                "Slowed, sped up, remix, canlı, akustik: hepsi bir arada",
                "Slowed, sped up, remix, live, acoustic, all in one place"
            ),
            Some(Cmd::Now(NowTab::Versions)),
        ),
        new(
            Icon::Pencil,
            t!("Şarkıya not", "Notes on songs"),
            t!(
                "Hatırası olan şarkılara not iliştir; çalarken karşına çıkar",
                "Pin a note to a song that means something; it shows up when the song plays"
            ),
            Some(Cmd::Note),
        ),
        new(
            Icon::Volume,
            t!("Konuşulunca kısılır", "Quieter when people talk"),
            t!(
                "Discord'da biri konuşunca müzik alçalır, susunca geri gelir",
                "The music lowers when someone talks on Discord and comes back after"
            ),
            Some(Cmd::Settings(t!("konuş", "talk"))),
        ),
        new(
            Icon::Clock,
            t!("Odaklan", "Focus"),
            t!(
                "Çalışma ve mola turları; molada müzik dinlenir",
                "Work and break rounds; the music rests on breaks too"
            ),
            Some(Cmd::Fun(Fun::Focus)),
        ),
        new(
            Icon::Moon,
            t!("Uykuya dal", "Fall asleep"),
            t!(
                "Müzik yavaşça kısılır, yağmur bir süre daha sürer",
                "The music fades slowly and the rain keeps going for a while"
            ),
            Some(Cmd::Fun(Fun::Sleep)),
        ),
        new(
            Icon::Sun,
            t!("Boşta sahnesi", "Idle scene"),
            t!(
                "Başından kalkınca saat, kapak ve sözler bütün pencerede",
                "Step away and the clock, cover and lyrics fill the window"
            ),
            Some(Cmd::Fun(Fun::Scene)),
        ),
    ]
}

impl App {
    /// Güncellenmişse ana sayfada haber verilir; ilk kurulumda her şey zaten yeni
    pub(super) fn check_whats_new(&mut self, first_run: bool) {
        if first_run {
            self.settings.seen_news = NEWS.to_owned();
            return;
        }
        let seen = &self.settings.seen_news;
        self.whats_new.ready = seen.is_empty() || version_newer(NEWS, seen);
    }

    pub(super) fn open_whats_new(&mut self) {
        self.whats_new = WhatsNew {
            ready: false,
            open: true,
        };
        if self.settings.seen_news != NEWS {
            self.settings.seen_news = NEWS.to_owned();
            self.save_settings();
        }
    }

    pub(super) fn whats_new_strip(&mut self, ui: &mut egui::Ui) {
        if !self.whats_new.ready {
            return;
        }
        let p = theme::p();
        let what = widgets::strip(
            ui,
            [
                theme::mix(p.accent, p.glow[0], 0.35),
                theme::darken(p.accent, 0.6),
            ],
            &tf!("RustCloud {} geldi", "RustCloud {} is here", NEWS),
            t!("Neler yeni, bir bak", "See what's new"),
        );
        match what {
            Some(Strip::Open) => self.open_whats_new(),
            Some(Strip::Hide) => {
                self.open_whats_new();
                self.whats_new.open = false;
            }
            None => {}
        }
    }

    pub(super) fn whats_new_window(&mut self, ctx: &egui::Context) {
        if !self.whats_new.open {
            return;
        }
        let mut open = !ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut go = None;
        egui::Window::new(tf!("RustCloud {} sürümünde yeni", "New in RustCloud {}", NEWS))
            .id(Id::new("whats_new"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .open(&mut open)
            .show(ctx, |ui| {
                let tall = peek(ctx.screen_rect().height() - 150.0, list().len().div_ceil(2));
                egui::ScrollArea::vertical()
                    .max_height(tall)
                    .min_scrolled_height(tall)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for pair in list().chunks(2) {
                            ui.horizontal(|ui| {
                                for n in pair {
                                    if cell(ui, n) {
                                        go = n.go.clone();
                                    }
                                }
                            });
                        }
                    });
            });
        self.whats_new.open = open && go.is_none();
        if let Some(c) = go {
            self.run_command(c);
        }
    }
}

/// Listenin boyu: hepsi sığmıyorsa son satır yarım görünsün ki devamı olduğu belli olsun
fn peek(room: f32, rows: usize) -> f32 {
    let step = CELL.y + 8.0;
    if rows as f32 * step <= room {
        return room;
    }
    ((room / step - 0.45).floor() + 0.45).max(1.45) * step
}

/// Bir yenilik kartı; tıklandıysa true
fn cell(ui: &mut egui::Ui, n: &New) -> bool {
    let p = theme::p();
    let sense = if n.go.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (r, resp) = ui.allocate_exact_size(CELL, sense);
    let lit = n.go.is_some() && resp.hovered();
    let paint = ui.painter();
    paint.rect_filled(r, theme::r(4.0, 12.0), if lit { p.surface_hi } else { p.surface });
    let badge = Rect::from_center_size(pos2(r.left() + 32.0, r.center().y), vec2(38.0, 38.0));
    paint.rect_filled(badge, theme::r(4.0, 11.0), theme::film(p.accent, 46));
    icons::paint(paint, n.icon, badge.shrink(11.0), p.accent);
    let x = badge.right() + 13.0;
    let w = r.right() - x - 12.0;
    let name = widgets::one_line(ui, n.name, theme::bold(14.0), p.text, w);
    let mut job = egui::text::LayoutJob::single_section(
        n.text.to_owned(),
        egui::TextFormat::simple(theme::regular(12.0), p.secondary),
    );
    job.wrap.max_width = w;
    job.wrap.max_rows = 2;
    let text = ui.fonts(|f| f.layout_job(job));
    let top = r.center().y - (name.size().y + 3.0 + text.size().y) / 2.0;
    let under = top + name.size().y + 3.0;
    ui.painter().galley(pos2(x, top), name, p.text);
    ui.painter().galley(pos2(x, under), text, p.secondary);
    lit && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
