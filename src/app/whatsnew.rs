//! Rust, app/whatsnew.rs, güncellemeden sonra "neler yeni" — ana sayfada bir şerit, tıklayınca pencere;
//! her kart anlattığı yeri açar

use super::eqpanel::SoundTab;
use super::palette::Cmd;
use super::widgets::{self, Strip};
use super::{App, LibTab};
use crate::icons::{self, Icon};
use crate::settings::NowLook;
use crate::theme;
use crate::util::version_newer;
use eframe::egui::{self, pos2, vec2, Align2, Id, Rect, Sense};

/// Aşağıdaki listenin anlattığı sürüm
const NEWS: &str = "0.12.0";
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
            Icon::Phone,
            t!("Telefondan kumanda", "Phone remote"),
            t!(
                "Karekodu okut: çal, atla, ara, sözleri oku. Kurulacak bir şey yok",
                "Scan the code to play, skip, search and read lyrics. Nothing to install"
            ),
            Some(Cmd::Phone(0)),
        ),
        new(
            Icon::People,
            t!("Parti modu", "Party mode"),
            t!(
                "Misafirler kendi telefonlarından şarkı ekler, kim ne ekledi sırada yazar",
                "Guests add songs from their own phones; the queue shows who added what"
            ),
            Some(Cmd::Phone(1)),
        ),
        new(
            Icon::Headphones,
            t!("En güzel yerini dinle", "Hear the best part"),
            t!(
                "Alt basılıyken bir şarkının üstüne gel: en vurucu 15 saniyesi çalar",
                "Hold Alt over a song to hear its best 15 seconds"
            ),
            Some(Cmd::Settings(t!("en güzel", "best part"))),
        ),
        new(
            Icon::Dj,
            t!("Dönen plak", "A spinning record"),
            t!(
                "“Şimdi çalıyor”da plak, poster ve sözler; plağı tut, çevirerek sar",
                "A record, a poster and lyrics in “Now playing”; grab the record to seek"
            ),
            Some(Cmd::Look(NowLook::Record)),
        ),
        new(
            Icon::Mic,
            t!("Kelime kelime karaoke", "Word-by-word karaoke"),
            t!(
                "Sözler söylendiği anda kelime kelime dolar",
                "Lyrics fill in word by word as they are sung"
            ),
            None,
        ),
        new(
            Icon::Lyrics,
            t!("Sözlerin Türkçesi", "Lyrics in your language"),
            t!(
                "Yabancı sözlerin altında çevirisi yazar; sözlerde “Türkçesi”ne bas",
                "Foreign lyrics get a translation under each line; press “Translation”"
            ),
            None,
        ),
        new(
            Icon::Quiz,
            t!("Şarkı bilmece", "Name that song"),
            t!(
                "Beğendiklerinden birinin 1 saniyesi çalar; bil bakalım hangisi",
                "You hear one second of a song you like. Which one is it?"
            ),
            Some(Cmd::Quiz),
        ),
        new(
            Icon::Sliders,
            t!("Kulaklığını seç", "Pick your headphones"),
            t!(
                "6.000 model arasından seninkini seç, ses ona göre düzelsin",
                "Choose yours from 6,000 models and the sound is corrected for it"
            ),
            Some(Cmd::Phones),
        ),
        new(
            Icon::Pin,
            t!("Şarkıya özel ses", "A sound of its own"),
            t!(
                "Hız, yankı ve ekolayzer o şarkı için hatırlanır, sıradakine karışmaz",
                "Speed, reverb and equalizer are remembered for one song only"
            ),
            Some(Cmd::Sound(SoundTab::Fx)),
        ),
        new(
            Icon::Speaker,
            t!("Çıkışı tek tuşla değiştir", "Switch outputs with a key"),
            t!(
                "Ctrl+O: kulaklıktan hoparlöre, hoparlörden kulaklığa",
                "Ctrl+O goes from headphones to speakers and back"
            ),
            Some(Cmd::Settings(t!("çıkış", "output"))),
        ),
        new(
            Icon::Plus,
            t!("Listene yakışanlar", "Goes well with your list"),
            t!(
                "Listelerinin altında öneriler var; beğendiğini tek tıkla ekle",
                "Suggestions under your playlists; add one with a single click"
            ),
            Some(Cmd::Lib(LibTab::Local)),
        ),
        new(
            Icon::Viz,
            t!("Yayın kartı", "Stream card"),
            t!(
                "OBS'de çalan şarkının kapağı ve adı, saydam zeminde",
                "The playing song with its cover in OBS, on a clear background"
            ),
            Some(Cmd::Phone(2)),
        ),
        new(
            Icon::Pause,
            t!("Yumuşak duraklatma", "Soft pause"),
            t!(
                "Duraklatınca ve atlayınca ses birden kesilmez, yumuşakça iner",
                "Pausing and skipping fade the sound instead of cutting it"
            ),
            None,
        ),
        new(
            Icon::Queue,
            t!("Nereden çalıyor", "Playing from"),
            t!(
                "Sıranın başladığı liste ya da sayfa yazar, tıklayınca oraya gidersin",
                "See which playlist or page the queue came from, and jump back to it"
            ),
            None,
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
                let tall = ctx.screen_rect().height() - 150.0;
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
