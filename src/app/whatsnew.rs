//! Rust, app/whatsnew.rs, güncellemeden sonra "neler yeni" — ana sayfada bir şerit, tıklayınca pencere;
//! her kart anlattığı yeri açar

use super::eqpanel::SoundTab;
use super::palette::Cmd;
use super::widgets::{self, Strip};
use super::{App, LibTab};
use crate::icons::{self, Icon};
use crate::theme;
use crate::util::version_newer;
use eframe::egui::{self, pos2, vec2, Align2, Id, Rect, Sense};

/// Aşağıdaki listenin anlattığı sürüm
const NEWS: &str = "0.11.0";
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
            t!("Yılbaşı gecesi", "New Year's Eve"),
            t!(
                "Gece yarısı geri sayım, havai fişekler ve yılından küçük bir özet",
                "A countdown to midnight, fireworks and a little look back at your year"
            ),
            Some(Cmd::NewYear),
        ),
        new(
            Icon::Palette,
            t!("Yaşayan temalar", "Living themes"),
            t!(
                "Yeni Yağmur teması; Sakura'da taç yaprakları, Kutup ışığı'nda ışıklar",
                "The new Rain theme, petals in Sakura and lights in Aurora"
            ),
            Some(Cmd::Settings("t")),
        ),
        new(
            Icon::Drop,
            t!("Ortam sesleri", "Ambience"),
            t!(
                "Müziğin altına yağmur, şömine, deniz… kendi karışımını kur",
                "Rain, a fireplace, the sea… mix your own under the music"
            ),
            Some(Cmd::Sound(SoundTab::Air)),
        ),
        new(
            Icon::Folder,
            t!("Dosyalarım", "My files"),
            t!(
                "Bilgisayarındaki MP3, FLAC ve diğerleri SoundCloud parçalarıyla aynı listelerde",
                "MP3, FLAC and more from your computer, in the same playlists as SoundCloud"
            ),
            Some(Cmd::Lib(LibTab::Files)),
        ),
        new(
            Icon::Refresh,
            t!("Başka yüklemesi", "Another upload"),
            t!(
                "Burada çalınamayan parçanın açık bir yüklemesi bulunur ve o çalar",
                "When a track can't play here, an open upload of it plays instead"
            ),
            None,
        ),
        new(
            Icon::Alarm,
            t!("Müzikle uyan", "Wake up to music"),
            t!(
                "Seçtiğin liste sabah yavaşça yükselerek seni uyandırır",
                "The playlist you choose wakes you up, slowly fading in"
            ),
            Some(Cmd::Alarm),
        ),
        new(
            Icon::Viz,
            t!("Yılın takvimi", "Your year in a grid"),
            t!(
                "Hangi gün ne kadar dinledin, istatistiklerde gün gün",
                "How much you listened, day by day, on the stats page"
            ),
            Some(Cmd::Stats),
        ),
        new(
            Icon::Library,
            t!("Listene kapak", "Playlist covers"),
            t!(
                "Listenin sayfasında kapağa tıkla ya da üstüne bir resim bırak",
                "Click the cover on a playlist's page, or drop a picture there"
            ),
            Some(Cmd::Lib(LibTab::Local)),
        ),
        new(
            Icon::Lyrics,
            t!("Sözlerin okunuşu", "Reading the lyrics"),
            t!(
                "Korece, Kiril ve Yunan harfli sözlerin altında nasıl okunduğu yazar",
                "Korean, Cyrillic and Greek lyrics show how they are read, line by line"
            ),
            None,
        ),
        new(
            Icon::Gear,
            t!("Yazı tipi ve renk", "Font and colour"),
            t!(
                "Kendi yazı tipin, Windows'un vurgu rengi ve üç kısayol takımı",
                "Your own font, the Windows accent colour and three shortcut sets"
            ),
            Some(Cmd::Settings("t")),
        ),
        new(
            Icon::Speaker,
            t!("Kulaklık çıkınca", "When headphones go"),
            t!(
                "Müzik durur, hoparlörden bir anda çalmaya başlamaz",
                "The music pauses instead of blasting from the speakers"
            ),
            Some(Cmd::Settings(t!("kulaklık", "headphones"))),
        ),
        new(
            Icon::Keyboard,
            t!("Dışarıdan yönet", "Control from outside"),
            t!(
                "Dosyayı RustCloud ile aç, tepsiden geç, komut satırından yönet: --help",
                "Open files with RustCloud, skip from the tray, use the command line: --help"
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
        let mut open = true;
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
