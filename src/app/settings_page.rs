//! Rust, app/settings_page.rs, Ayarlar sayfası (aranabilir bölümler/satırlar), giriş ve kısayollar pencereleri.
//! Ekolayzer ve efektler burada değil, alt çubuğun sağındaki panelde; ayarlarda yalnızca oraya giden düğmeler var.

use super::eqpanel::SoundTab;
use super::widgets::{self, toggle};
use super::App;
use crate::discord::Discord;
use crate::i18n::{self, LangPref};
use crate::scene::{self, Scene};
use crate::settings::{Autostart, BarViz, PeekMode, StartPage, ThemePref};
use crate::theme::{self, ACCENTS};
use crate::themes;
use crate::winext;
use eframe::egui::{self, vec2, Align, Frame, Layout, Margin, RichText, Sense, Stroke};

type Control = Box<dyn FnOnce(&mut App, &mut egui::Ui)>;

/// Ayar satırı: başlık, açıklama (aramada ikisine de bakılır) ve kontrol
struct Row {
    title: String,
    desc: String,
    /// kontrol sağda değil, altta tam genişlikte
    wide: bool,
    control: Control,
}

fn row(title: &str, desc: &str, control: impl FnOnce(&mut App, &mut egui::Ui) + 'static) -> Row {
    Row {
        title: title.to_owned(),
        desc: desc.to_owned(),
        wide: false,
        control: Box::new(control),
    }
}

fn wide(title: &str, desc: &str, control: impl FnOnce(&mut App, &mut egui::Ui) + 'static) -> Row {
    Row {
        wide: true,
        ..row(title, desc, control)
    }
}

/// Yalnızca bir ayarı açıp kapatan satır
fn switch(title: &str, desc: &str, get: fn(&mut crate::settings::Settings) -> &mut bool) -> Row {
    row(title, desc, move |a, ui| {
        if toggle(ui, get(&mut a.settings)).changed() {
            a.apply_fx();
            a.save_settings();
        }
    })
}

fn matches(filter: &str, texts: &[&str]) -> bool {
    filter.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(filter))
}

fn link(ui: &mut egui::Ui, url: &str) {
    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
}

impl App {
    /// Bölüm kartı; süzgece uyan satır yoksa çizilmez. Bölüm adı uyuyorsa tüm satırlar görünür.
    fn section(&mut self, ui: &mut egui::Ui, filter: &str, title: &str, rows: Vec<Row>) -> bool {
        let all = matches(filter, &[title]);
        let rows: Vec<Row> = rows
            .into_iter()
            .filter(|r| all || matches(filter, &[&r.title, &r.desc]))
            .collect();
        if rows.is_empty() {
            return false;
        }
        let p = theme::p();
        ui.add_space(12.0);
        ui.label(RichText::new(title).font(theme::bold(18.0)).color(p.text));
        ui.add_space(8.0);
        Frame::none()
            .fill(if p.classic && p.dark {
                theme::mix(p.bg, p.surface, 0.45)
            } else {
                p.card
            })
            .stroke(Stroke::new(1.0_f32, p.outline))
            .rounding(theme::r(10.0, 14.0))
            .inner_margin(Margin {
                left: 20.0,
                right: 20.0,
                top: 14.0,
                bottom: 4.0,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width().min(860.0));
                for r in rows {
                    self.draw_row(ui, r);
                }
            });
        ui.add_space(8.0);
        true
    }

    fn draw_row(&mut self, ui: &mut egui::Ui, r: Row) {
        let p = theme::p();
        let label = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(&r.title).size(15.0).color(p.text));
            if !r.desc.is_empty() {
                ui.label(RichText::new(&r.desc).size(12.5).color(p.secondary));
            }
        };
        if r.wide {
            label(ui);
            ui.add_space(8.0);
            (r.control)(self, ui);
        } else {
            ui.horizontal(|ui| {
                ui.set_min_height(42.0);
                let w = (ui.available_width() - 330.0).max(200.0);
                // açıklaması olmayan satırda ad, anahtarla aynı hizada
                let layout = if r.desc.is_empty() {
                    Layout::left_to_right(Align::Center)
                } else {
                    Layout::top_down(Align::Min)
                };
                ui.allocate_ui_with_layout(vec2(w, 42.0), layout, |ui| {
                    ui.set_min_height(42.0);
                    label(ui)
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // kaydırıcı ile yanındaki değer kutusu aynı hizada dursun
                    ui.spacing_mut().interact_size.y = 28.0;
                    (r.control)(self, ui)
                });
            });
        }
        ui.add_space(12.0);
    }

    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let sa = self.page_scroll("settings");
        let out = sa.show(ui, |ui| {
            ui.set_max_width((ui.available_width() - theme::SCROLL_GUTTER).min(900.0));
            ui.add_space(18.0);
            ui.label(
                RichText::new(t!("Ayarlar", "Settings"))
                    .font(theme::bold(30.0))
                    .color(p.text),
            );
            ui.add_space(10.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.settings_filter)
                    .hint_text(t!("Ayarlarda ara", "Search settings"))
                    .desired_width(400.0)
                    .margin(vec2(12.0, 8.0)),
            );
            let f = self.settings_filter.trim().to_lowercase();
            let sections = [
                (t!("Görünüm", "Appearance"), self.rows_look()),
                (t!("Oynatma", "Playback"), self.rows_playback()),
                (t!("Ses", "Sound"), self.rows_sound()),
                (t!("Listeler ve veriler", "Playlists & data"), self.rows_data()),
                (t!("Uygulama", "Application"), self.rows_app()),
                (t!("Bağlantılar", "Connections"), self.rows_connections()),
                (t!("Güncelleme ve hakkında", "Updates & about"), self.rows_about()),
            ];
            let mut any = false;
            for (title, rows) in sections {
                any |= self.section(ui, &f, title, rows);
            }
            if !any {
                ui.add_space(30.0);
                ui.label(
                    RichText::new(tf!(
                        "“{}” için ayar yok",
                        "No settings for “{}”",
                        self.settings_filter.trim()
                    ))
                    .font(theme::bold(18.0))
                    .color(p.text),
                );
                ui.label(
                    RichText::new(t!(
                        "Daha az kelime dene ya da yazımı kontrol et.",
                        "Try fewer words, or check the spelling."
                    ))
                    .color(p.secondary),
                );
            }
            ui.add_space(40.0);
        });
        self.page.scroll = out.state.offset.y;
    }

    fn rows_look(&self) -> Vec<Row> {
        let classic = self.settings.look == themes::CLASSIC;
        let mut v = vec![
            wide(
                t!("Tema", "Theme"),
                t!(
                    "Düzen hep SoundCloud'unki, değişen renkler ve köşeler. Her temanın koyu ve açık hali var.",
                    "The layout is always SoundCloud's; colours and corners change. Every theme comes in dark and light."
                ),
                |a, ui| a.theme_gallery(ui),
            ),
            row(
                t!("Koyu / açık", "Dark / light"),
                t!("Açık, koyu ya da sistem görünümü.", "Light, dark or follow the system."),
                |a, ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for t in [ThemePref::Light, ThemePref::Dark, ThemePref::System] {
                        if widgets::chip(ui, theme_label(t), a.settings.theme == t).clicked() {
                            a.settings.theme = t;
                            a.apply_theme();
                            a.save_settings();
                        }
                    }
                },
            ),
            row(
                t!("Vurgu rengi", "Accent colour"),
                t!("Düğmelerin ve dalga formunun rengi.", "Colour of buttons and the waveform."),
                |a, ui| a.accent_row(ui),
            ),
            row(
                t!("Rengi kapaktan al", "Accent from the cover"),
                t!("Vurgu rengi çalan parçanın kapağına uysun.", "The accent follows the playing track's cover."),
                |a, ui| {
                    if toggle(ui, &mut a.settings.accent_art).changed() {
                        a.apply_theme();
                        a.save_settings();
                    }
                },
            ),
        ];
        if !classic {
            v.push(row(
                t!("Arka plan", "Background"),
                t!(
                    "Çalan parçanın bulanık kapağı, temanın ışıkları ya da düz renk.",
                    "The playing track's blurred cover, the theme's own glow, or a flat colour."
                ),
                |a, ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    // sağdan sola dizilir
                    for (name, cover, glow) in [
                        (t!("Düz", "Flat"), false, false),
                        (t!("Tema ışığı", "Theme glow"), false, true),
                        (t!("Kapak", "Cover"), true, true),
                    ] {
                        let s = &mut a.settings;
                        let on = s.ambient == cover && (cover || s.glow == glow);
                        if widgets::chip(ui, name, on).clicked() {
                            (s.ambient, s.glow) = (cover, glow);
                            a.apply_theme();
                            a.save_settings();
                        }
                    }
                },
            ));
        }
        v.push(Row {
            wide: true,
            ..row(
                t!("Manzara", "Scenery"),
                t!(
                    "Arkada yaşayan görüntü. Canlı temalar kendininkiyle gelir; istediğini başka temaya da koyabilirsin.",
                    "The living picture behind the app. Live themes bring their own; you can put any of them on another theme too."
                ),
                |a, ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                        let first = [
                            (t!("Temanınki", "Theme's own"), ""),
                            (t!("Yok", "None"), scene::OFF),
                        ];
                        let all = Scene::ALL.into_iter().map(|s| (s.name(), s.key()));
                        for (name, key) in first.into_iter().chain(all) {
                            if widgets::chip(ui, name, a.settings.scene == key).clicked() {
                                a.settings.scene = key.to_owned();
                                a.save_settings();
                            }
                        }
                    });
                },
            )
        });
        if !classic || self.scene().is_some() {
            v.push(switch(
                t!("Arka plan hareket etsin", "Moving background"),
                t!(
                    "Müzikle nefes alır, manzara yaşar. Kapatırsan durağan kalır, işlemciyi daha az yorar.",
                    "Breathes with the music and keeps the scenery alive. Turn off for a still picture and less CPU use."
                ),
                |s| &mut s.ambient_motion,
            ));
        }
        v.push(Row {
            wide: true,
            ..row(
                t!("Boşta sahnesi", "Idle scene"),
                t!(
                    "Müzik çalarken bilgisayarın başından kalkınca saat, kapak ve sözler bütün pencereyi kaplar. Fareyi oynatınca geri dönersin.",
                    "When music plays and you step away, the clock, cover and lyrics take over the window. Move the mouse to come back."
                ),
                |a, ui| a.scene_rows(ui),
            )
        });
        v.push(row(
            t!("Yılbaşı gecesi", "New Year's Eve"),
            t!(
                "31 Aralık'ta geri sayım, gece yarısı havai fişekler ve yılının özeti.",
                "A countdown on 31 December, fireworks at midnight and your year in review."
            ),
            |a, ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if toggle(ui, &mut a.settings.new_year).changed() {
                    a.save_settings();
                }
                if widgets::pill(ui, t!("Şimdi izle", "Watch now"), false).clicked() {
                    a.rehearse_new_year();
                }
            },
        ));
        v.extend([
            switch(
                t!(
                    "Sayfa başlığı kapağın renginde",
                    "Page headers in the cover's colour"
                ),
                "",
                |s| &mut s.art_color,
            ),
            switch(
                t!("Kompakt parça listesi", "Compact track list"),
                t!(
                    "Her parçayı kapaksız, tek satırda göster.",
                    "Show each track on one line without a cover."
                ),
                |s| &mut s.compact,
            ),
            row(
                t!("Arayüz büyüklüğü", "Interface size"),
                t!("Ctrl + ve Ctrl − ile de değişir.", "Also with Ctrl + and Ctrl −."),
                |a, ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for z in [1.5f32, 1.25, 1.1, 1.0, 0.9] {
                        let on = (a.settings.zoom - z).abs() < 0.01;
                        if widgets::chip(ui, &tf!("%{:.0}", "{:.0}%", z * 100.0), on).clicked() {
                            ui.ctx().set_zoom_factor(z);
                        }
                    }
                },
            ),
            row(
                t!("Yazı tipi", "Font"),
                t!(
                    "Bilgisayarındaki bir yazı tipiyle değiştir.",
                    "Use another font from your computer."
                ),
                |a, ui| a.font_row(ui),
            ),
            row(
                t!("Oynatıcı çubuğu görselleştiricisi", "Player bar visualizer"),
                t!(
                    "Alt çubukta küçük spektrum ya da dalga.",
                    "A small spectrum or waveform in the player bar."
                ),
                |a, ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for v in [BarViz::Wave, BarViz::Spectrum, BarViz::Off] {
                        if widgets::chip(ui, viz_label(v), a.settings.bar_viz == v).clicked() {
                            a.settings.bar_viz = v;
                            a.save_settings();
                        }
                    }
                },
            ),
            row(t!("Dil", "Language"), "Türkçe, English", |a, ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for l in [LangPref::English, LangPref::Turkish, LangPref::System] {
                    if widgets::chip(ui, lang_label(l), a.settings.lang == l).clicked() {
                        a.settings.lang = l;
                        i18n::apply(l);
                        a.save_settings();
                    }
                }
            }),
            switch(
                t!(
                    "Ana sayfada “Bugün ne yapalım?”",
                    "“What shall we do today?” on Home"
                ),
                t!(
                    "Keşif, oyun ve günün anısı için üç kart.",
                    "Three cards: discovery, a game and the memory of the day."
                ),
                |s| &mut s.home_fun,
            ),
            switch(
                t!("Rozet kazanınca haber ver", "Tell me about new badges"),
                t!(
                    "Anıların sayfasındaki rozetler için küçük bir kart iner.",
                    "A small card drops in for badges on the Your memories page."
                ),
                |s| &mut s.badges,
            ),
            row(
                t!("Açılış sayfası", "Start page"),
                t!(
                    "RustCloud açılınca hangi sayfa gelsin.",
                    "Which page to show when RustCloud opens."
                ),
                |a, ui| {
                    egui::ComboBox::from_id_salt("start_page")
                        .selected_text(start_label(a.settings.start_page))
                        .show_ui(ui, |ui| {
                            for s in [
                                StartPage::Home,
                                StartPage::Feed,
                                StartPage::Library,
                                StartPage::Likes,
                                StartPage::Lists,
                            ] {
                                if ui
                                    .selectable_value(&mut a.settings.start_page, s, start_label(s))
                                    .changed()
                                {
                                    a.save_settings();
                                }
                            }
                        });
                },
            ),
        ]);
        v
    }

    fn font_row(&mut self, ui: &mut egui::Ui) {
        let all = crate::fonts::offered();
        let now = self.settings.font.clone();
        let own = t!("Sistemin", "System").to_owned();
        let stem = |p: &str| {
            std::path::Path::new(p)
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        };
        let shown = match all.iter().find(|(_, p)| *p == now) {
            Some((n, _)) => (*n).to_owned(),
            None if now.is_empty() => own.clone(),
            None => stem(&now),
        };
        let mut pick = None;
        egui::ComboBox::from_id_salt("font")
            .selected_text(shown)
            .width(160.0)
            .show_ui(ui, |ui| {
                let list = all.iter().map(|(n, p)| (*n, p.as_str()));
                for (name, path) in std::iter::once((own.as_str(), "")).chain(list) {
                    if ui.selectable_label(now == path, name).clicked() {
                        pick = Some(path.to_owned());
                    }
                }
                ui.separator();
                if ui
                    .selectable_label(false, t!("Dosyadan seç…", "Choose a file…"))
                    .clicked()
                {
                    self.pick(crate::files::Pick::Font);
                }
            });
        if let Some(p) = pick {
            self.use_font(&p);
        }
    }

    fn accent_row(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        ui.spacing_mut().item_spacing.x = 6.0;
        // istediğin renk
        let mut c = p.accent;
        if ui
            .color_edit_button_srgba(&mut c)
            .on_hover_text(t!("Başka renk seç", "Pick any colour"))
            .changed()
        {
            self.settings.accent_system = false;
            self.settings.accent = theme::rgb_u32(c);
            self.apply_theme();
            self.save_settings();
        }
        for (tr, en, c) in ACCENTS.iter().rev() {
            let sel = !self.settings.accent_system && self.settings.accent == theme::rgb_u32(*c);
            let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
            ui.painter().circle_filled(r.center(), 10.0, *c);
            if sel {
                ui.painter()
                    .circle_stroke(r.center(), 12.0, Stroke::new(2.0_f32, p.text));
            }
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if i18n::en() { *en } else { *tr })
                .clicked()
            {
                self.settings.accent_system = false;
                self.settings.accent = theme::rgb_u32(*c);
                self.apply_theme();
                self.save_settings();
            }
        }
        let sys = self.settings.accent_system;
        if winext::SUPPORTED && widgets::chip(ui, t!("Windows'unki", "Windows' own"), sys).clicked() {
            self.settings.accent_system = true;
            self.apply_theme();
            self.save_settings();
        }
        let own = self.settings.accent == 0 && !sys;
        if widgets::chip(ui, t!("Temanınki", "Theme's own"), own).clicked() && !own {
            self.settings.accent_system = false;
            self.settings.accent = 0;
            self.apply_theme();
            self.save_settings();
        }
    }

    fn rows_playback(&self) -> Vec<Row> {
        let mut v = vec![
            switch(
                t!("Otomatik oynatma", "Autoplay"),
                t!("Liste bitince benzer parçaları çalmaya devam et.", "Keep playing similar tracks when your music ends."),
                |s| &mut s.autoplay,
            ),
            row(
                t!("Kaldığın yerden devam et", "Resume where you left off"),
                t!("Açılışta son sırayı ve parçayı geri getir; oynata basınca kaldığı saniyeden sürer.", "Bring back your last queue and track on start; press play to continue from the same second."),
                |a, ui| {
                    if toggle(ui, &mut a.settings.resume).changed() {
                        a.save_settings();
                        if !a.settings.resume {
                            crate::local::save_resume(&crate::local::Resume::default());
                        }
                    }
                },
            ),
            row(
                t!("Geçişli çalma", "Crossfade"),
                t!("Parça biterken sıradaki üst üste binerek başlasın. 0 = geçiş yok, yine de boşluksuz (gapless) çalar.", "Overlap the end of a track with the next one. 0 = no overlap, still gapless."),
                |a, ui| {
                    let s = ui.add(egui::Slider::new(&mut a.settings.crossfade, 0..=12).suffix(t!(" sn", " s")));
                    if s.drag_stopped() || (s.changed() && !s.dragged()) {
                        a.save_settings();
                    }
                },
            ),
            row(
                t!("Otomatik DJ", "Auto DJ"),
                t!("Sıradaki parçayı vuruşu vuruşuna bindirir: tempoları yakınsa eşitler, bası ortada değiştirir. Ritmi belirsiz parçalarda yukarıdaki sürede yumuşak geçiş yapar (0 ise 5 sn).", "Lines the next track up beat for beat: matches close tempos and swaps the bass halfway. Tracks without a clear beat get a soft fade of the length above (5 s if it is 0)."),
                |a, ui| {
                    let mut on = a.settings.auto_dj;
                    if toggle(ui, &mut on).changed() {
                        a.set_auto_dj(on);
                    }
                },
            ),
            switch(
                t!("Sondaki sessizliği atla", "Skip silent endings"),
                t!("Müzik bitip parça sürüyorsa beklemeden sıradakine geç.", "Move on when the music is over but the track isn't."),
                |s| &mut s.skip_silence,
            ),
            row(
                t!("Akıllı karıştırma", "Smart shuffle"),
                t!("Karıştırırken araya çalana benzer parçalar da girsin.", "Mix in tracks like the one playing while shuffling."),
                |a, ui| {
                    let mut on = a.settings.smart_shuffle;
                    if toggle(ui, &mut on).changed() {
                        a.settings.smart_shuffle = on;
                        a.save_settings();
                        if a.shuffle {
                            a.set_smart_shuffle(on);
                        }
                    }
                },
            ),
            row(
                t!("En güzel yerini dinle", "Hear the best part"),
                t!("Şarkının üstüne gelince en vurucu 15 saniyesi çalar, çekilince müziğin kaldığı yerden sürer.", "Point at a song to hear its best 15 seconds; your music carries on when you move away."),
                |a, ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for (mode, name) in [
                        (PeekMode::Off, t!("Kapalı", "Off")),
                        (PeekMode::Hover, t!("Üstünde durunca", "On hover")),
                        (PeekMode::Alt, t!("Alt basılıyken", "While holding Alt")),
                    ] {
                        if widgets::chip(ui, name, a.settings.peek == mode).clicked() {
                            a.settings.peek = mode;
                            a.save_settings();
                        }
                    }
                },
            ),
            switch(
                t!("Kaydırarak keşfette kendiliğinden geç", "Move on by itself in Swipe to discover"),
                t!("15 saniye dolunca sıradaki karta geçer; kapalıyken sen kaydırana kadar bekler.", "Goes to the next card after 15 seconds; off, it waits for you to swipe."),
                |s| &mut s.swipe_auto,
            ),
            switch(
                t!("Müstehcen sözlü parçaları gizle", "Hide explicit tracks"),
                t!("“E” işaretli parçalar listelerde, aramada ve sırada görünmez (sanatçı işaretlemişse).", "Tracks marked “E” stay out of lists, search and the queue (when the artist marked them)."),
                |s| &mut s.hide_explicit,
            ),
            switch(
                t!("Setlerde kaldığın yer", "Remember my place in sets"),
                t!("10 dakikadan uzun set, miks ve podcast'ler kaldığın yerden sürer.", "Sets, mixes and podcasts over 10 minutes pick up where you left off."),
                |s| &mut s.keep_places,
            ),
            row(
                t!("Akan yorumlar", "Flowing comments"),
                t!("Zamanlı yorumlar, anı gelince dalga formunun üstünde belirir.", "Timed comments pop up above the waveform when their moment comes."),
                |a, ui| {
                    let mut on = a.settings.flow_comments;
                    if toggle(ui, &mut on).changed() {
                        a.set_flow(on);
                    }
                },
            ),
            row(
                t!("Uyku zamanlayıcısı", "Sleep timer"),
                t!("Belirli bir süre sonra ya da parça bitince durdur.", "Stop after a while or when the track ends."),
                |a, ui| a.sleep_button(ui),
            ),
            row(
                t!("Müzikle uyan", "Wake up to music"),
                t!("Seçtiğin saatte listeni çalar, sesi yavaşça yükseltir. Bilgisayar açık kalmalı.", "Plays your list at the time you pick, fading in slowly. The computer has to stay on."),
                |a, ui| {
                    let label = a.alarm_label();
                    let text = label.clone().unwrap_or_else(|| t!("Kur", "Set").to_owned());
                    if widgets::pill(ui, &text, label.is_some()).clicked() {
                        a.waker.open = true;
                    }
                },
            ),
            switch(
                t!("Çalınamayanın başka yüklemesini bul", "Find another upload when a track can't play"),
                t!("SoundCloud'un yalnızca kendi sitesinde çaldığı parçaların açık bir kopyasını ya da senin dosyanı çalar.", "Plays an open copy, or your own file, for tracks SoundCloud keeps to its own site."),
                |s| &mut s.auto_other,
            ),
        ];
        if !self.blocked.is_empty() {
            v.push(row(
                t!("Önerilmeyenler", "Blocked from suggestions"),
                &tf!(
                    "“Bunu önerme” dediğin {} parça ve sanatçı.",
                    "{} tracks and artists you chose not to see.",
                    self.blocked.len()
                ),
                |a, ui| {
                    if widgets::pill(ui, t!("Hepsini geri al", "Allow all again"), false).clicked() {
                        a.blocked.clear();
                        crate::local::save_blocked(&a.blocked);
                    }
                },
            ));
        }
        v
    }

    fn rows_sound(&self) -> Vec<Row> {
        let mut v = vec![
            row(
                t!("Ekolayzer", "Equalizer"),
                t!("Sağ alttaki sürgü simgesinde: 10 bant, hazır ayarlar (bas, tiz, vokal). Kısayol Ctrl+E.", "In the slider icon at the bottom right: 10 bands and presets (bass, treble, vocal). Shortcut Ctrl+E."),
                |a, ui| {
                    if widgets::accent_button(ui, t!("Aç", "Open")).clicked() {
                        a.sound = Some(SoundTab::Eq);
                    }
                },
            ),
            row(
                t!("Kulaklığın", "Your headphones"),
                t!("Modelini seçersen ses ona göre düzelir; seçim ses çıkışıyla birlikte hatırlanır.", "Pick your model and the sound is corrected for it; remembered per audio output."),
                |a, ui| {
                    let name = a.phones_now().map(|x| x.name.clone());
                    let label = name.as_deref().unwrap_or(t!("Seç", "Pick"));
                    if widgets::pill(ui, label, false).clicked() {
                        a.open_phones();
                    }
                },
            ),
            row(
                t!("Hız ve efektler", "Speed and effects"),
                t!("Nightcore, slowed + reverb, 8D, ton (transpoze), vokal kısma, yankı.", "Nightcore, slowed + reverb, 8D, pitch (transpose), vocal cut, reverb."),
                |a, ui| {
                    if widgets::pill(ui, t!("Aç", "Open"), false).clicked() {
                        a.sound = Some(SoundTab::Fx);
                    }
                },
            ),
            row(
                t!("Şarkıya özel ses", "Songs with their own sound"),
                t!("Ses panelinde “Bu şarkı hep böyle çalsın” dediğin şarkılar.", "Songs you chose to “always play like this” in the sound panel."),
                |a, ui| {
                    let n = crate::sounds::list().len();
                    if widgets::pill(ui, &tf!("{} şarkı", "{} songs", n), false).clicked() {
                        a.own.list_open = true;
                    }
                },
            ),
            row(
                t!("Ortam sesleri", "Ambience"),
                t!("Müziğin altına yağmur, şömine, rüzgâr, deniz, yaz gecesi ya da plak cızırtısı.", "Rain, a fireplace, wind, the sea, a summer night or vinyl crackle under your music."),
                |a, ui| {
                    if widgets::pill(ui, t!("Aç", "Open"), false).clicked() {
                        a.sound = Some(SoundTab::Air);
                    }
                },
            ),
            switch(
                t!("Kulaklık çıkınca duraklat", "Pause when headphones are unplugged"),
                t!("Müzik birdenbire hoparlörden çalmaya başlamasın.", "So the music doesn't suddenly blast from the speakers."),
                |s| &mut s.pause_unplugged,
            ),
            switch(
                t!("Ses seviyesini eşitle", "Even out volume"),
                t!("Kısık ve gürültülü parçalar aynı yükseklikte çalar (-14 LUFS).", "Quiet and loud tracks play at the same level (-14 LUFS)."),
                |s| &mut s.normalize,
            ),
            row(
                t!("Ses çıkışı", "Audio output"),
                t!("Varsayılanda bırakırsan kulaklık takınca kendiliğinden oraya geçer.", "Leave it on the default to follow your headphones automatically."),
                |a, ui| {
                    let list = devices(ui);
                    let def = t!("Sistem varsayılanı", "System default");
                    let cur = if a.settings.output_device.is_empty() {
                        def.to_owned()
                    } else {
                        a.settings.output_device.clone()
                    };
                    let mut pick = a.settings.output_device.clone();
                    egui::ComboBox::from_id_salt("audio_out")
                        .selected_text(cur)
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut pick, String::new(), def);
                            for d in &list {
                                ui.selectable_value(&mut pick, d.clone(), d);
                            }
                        });
                    a.choose_output(pick);
                },
            ),
            row(
                t!("Çıkışlar arasında geçiş", "Switching outputs"),
                t!("Ctrl+O sesi sıradaki çıkışa geçirir. Yalnızca ikisi arasında gidip gelsin istersen onları seç.", "Ctrl+O moves the sound to the next output. Pick two to go back and forth between just those."),
                |a, ui| {
                    let list = devices(ui);
                    let n = a.settings.outputs.iter().filter(|o| list.contains(o)).count();
                    let label = match n {
                        0 | 1 => t!("Hepsi", "All").to_owned(),
                        n => tf!("{} çıkış", "{} outputs", n),
                    };
                    egui::ComboBox::from_id_salt("audio_cycle")
                        .selected_text(label)
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            for d in &list {
                                let mut on = a.settings.outputs.contains(d);
                                if ui.checkbox(&mut on, d).changed() {
                                    a.settings.outputs.retain(|o| o != d);
                                    if on {
                                        a.settings.outputs.push(d.clone());
                                    }
                                    a.save_settings();
                                }
                            }
                        });
                },
            ),
        ];
        if crate::duck::SUPPORTED {
            v.push(Row {
                wide: true,
                ..row(
                    t!("Biri konuşunca müziği kıs", "Turn the music down when someone talks"),
                    t!("Discord, Teams, Zoom gibi sohbetlerden ses gelince müzik yumuşakça iner, susunca geri gelir. Ses kaydedilmez, yalnızca düzeyine bakılır.", "When a voice comes from Discord, Teams, Zoom and the like, the music dips and comes back after. Nothing is recorded; only the level is read."),
                    |a, ui| a.duck_row(ui),
                )
            });
        }
        v
    }

    fn rows_data(&self) -> Vec<Row> {
        vec![
            row(
                t!("“+” hangi listeye eklesin", "Where “+” adds"),
                t!("Parçaların üstündeki “+” ve Ctrl+D tek tuşla bu listeye ekler.", "The “+” on tracks and Ctrl+D add here with one click."),
                |a, ui| {
                    let names = a.quick_names();
                    let cur = a.quick_target();
                    let text = names
                        .iter()
                        .find(|n| Some(n.0) == cur)
                        .map_or(t!("Favorilerim (yeni)", "My favourites (new)"), |n| n.1.as_str());
                    egui::ComboBox::from_id_salt("quick_list")
                        .selected_text(text)
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            for (id, name) in &names {
                                if ui.selectable_label(Some(*id) == cur, name).clicked() {
                                    a.settings.quick_list = Some(*id);
                                    a.save_settings();
                                }
                            }
                        });
                },
            ),
            row(
                t!("Spotify / YouTube'dan aktar", "Import from Spotify / YouTube"),
                t!("Herkese açık liste bağlantısı, CSV, M3U ya da düz metin; SoundCloud'da eşleştirilir.", "A public playlist link, CSV, M3U or plain text, matched on SoundCloud."),
                |a, ui| {
                    if widgets::pill(ui, t!("Aktar", "Import"), false).clicked() {
                        a.open_importer(String::new());
                    }
                },
            ),
            row(
                t!("Yedek", "Backup"),
                t!("Listelerin, beğenilerin ve takiplerin tek dosyada. Geri yüklemek için dosyayı pencereye bırak.", "Your playlists, likes and follows in one file. Drop the file on the window to restore."),
                |a, ui| {
                    if widgets::pill(ui, t!("Yedekle", "Back up"), false).clicked() {
                        a.export_backup();
                    }
                },
            ),
            row(
                t!("Önbellek", "Cache"),
                t!("Son çalınan parçalar diskte tutulur; tekrar çalınca anında başlar. 0 = kapalı.", "Recently played tracks are kept on disk and start instantly next time. 0 = off."),
                |a, ui| {
                    if widgets::pill(ui, t!("Temizle", "Clear"), false).clicked() {
                        crate::cache::clear();
                        a.cache_usage = None;
                        a.clear_art();
                        a.notify(t!("Önbellek temizlendi", "Cache cleared"), false);
                    }
                    let (n, bytes) = *a.cache_usage.get_or_insert_with(crate::cache::usage);
                    ui.label(
                        RichText::new(tf!("{} · {} MB", "{} · {} MB", n, bytes / (1024 * 1024)))
                            .size(12.0)
                            .color(theme::p().secondary),
                    );
                    ui.spacing_mut().slider_width = 80.0;
                    let s = ui.add(egui::Slider::new(&mut a.settings.cache_tracks, 0..=100));
                    if s.drag_stopped() || (s.changed() && !s.dragged()) {
                        a.save_settings();
                        crate::cache::prune(a.settings.cache_tracks as usize);
                        a.cache_usage = None;
                    }
                },
            ),
            row(
                t!("Veri klasörü", "Data folder"),
                t!("Ayarlar, listeler ve geçmiş yalnızca bu bilgisayarda durur.", "Settings, playlists and history stay only on this computer."),
                |_, ui| {
                    if widgets::pill(ui, t!("Klasörü aç", "Open folder"), false).clicked() {
                        if let Some(dir) = crate::session::config_dir() {
                            let _ = std::fs::create_dir_all(&dir);
                            link(ui, &format!("file://{}", dir.display()));
                        }
                    }
                },
            ),
        ]
    }

    fn rows_app(&self) -> Vec<Row> {
        let mut v = Vec::new();
        if self.desktop.has_tray() {
            v.push(switch(
                t!(
                    "Pencere kapanınca çalmaya devam et",
                    "Keep music playing when the window closes"
                ),
                t!(
                    "Kapat düğmesi RustCloud'u tepsiye gizler.",
                    "The close button hides RustCloud in the tray."
                ),
                |s| &mut s.keep_playing_on_close,
            ));
        }
        v.push(row(
            t!("Bilgisayarla başlat", "Start with your computer"),
            t!(
                "Oturum açınca RustCloud kendiliğinden açılsın.",
                "Open RustCloud when you sign in to your computer."
            ),
            |a, ui| {
                let before = a.settings.autostart;
                egui::ComboBox::from_id_salt("autostart")
                    .selected_text(autostart_label(before))
                    .show_ui(ui, |ui| {
                        for m in [Autostart::Off, Autostart::Window, Autostart::Tray] {
                            ui.selectable_value(&mut a.settings.autostart, m, autostart_label(m));
                        }
                    });
                if a.settings.autostart != before {
                    a.save_settings();
                    if let Err(e) = crate::desktop::set_autostart(a.settings.autostart) {
                        a.notify(
                            tf!("Başlangıç ayarlanamadı: {}", "Couldn't set startup: {}", e),
                            true,
                        );
                    }
                }
            },
        ));
        v.push(switch(
            t!("Medya tuşları", "Media keys"),
            t!(
                "Klavyedeki oynat/sonraki tuşları ve sistemin medya penceresi. Yeniden başlatınca uygulanır.",
                "Keyboard play/next keys and the system media overlay. Applies after a restart."
            ),
            |s| &mut s.media_keys,
        ));
        v.push(switch(
            t!("Parça değişince bildirim", "Notify on track change"),
            t!(
                "Yalnızca başka pencereye bakarken ya da tepsideyken; ses çıkarmaz.",
                "Only while you're in another window or it's in the tray; makes no sound."
            ),
            |s| &mut s.notify_track,
        ));
        v.push(row(
            t!(
                "Takip ettiklerinden yeni parça bildirimi",
                "Notify on new tracks from artists you follow"
            ),
            t!(
                "RustCloud açıkken arada bir bakar; tıklayınca Akış açılır.",
                "Checks now and then while RustCloud is running; click to open your Feed."
            ),
            |a, ui| {
                if toggle(ui, &mut a.settings.notify_news).changed() {
                    a.sync_news();
                    a.save_settings();
                }
            },
        ));
        if winext::SUPPORTED {
            v.push(row(
                t!("Her yerden kısayollar", "Shortcuts everywhere"),
                &tf!(
                    "Oyundayken de çalışır: {} çalar, ←/→ parça, ↑/↓ ses, D listeye ekler, B beğenir, O ses çıkışını değiştirir, F arama kutusunu açar, S çalan şarkıyı tanır.",
                    "Works in games too: {} plays, ←/→ track, ↑/↓ volume, D adds to a list, B likes, O switches the output, F opens the search box, S names the song playing.",
                    winext::hotkey_name(self.settings.hotkey_base, t!("Boşluk", "Space"))
                ),
                |a, ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if toggle(ui, &mut a.settings.hotkeys).changed() {
                        a.save_settings();
                    }
                    for (i, name) in winext::HOTKEY_BASES.iter().enumerate().rev() {
                        if widgets::chip(ui, name, a.settings.hotkey_base == i).clicked() {
                            a.settings.hotkey_base = i;
                            a.hotkeys = None; // yeni takımla yeniden kurulur
                            a.save_settings();
                        }
                    }
                },
            ));
            v.push(switch(
                t!("Çalarken ekran kapanmasın", "Keep the screen on while playing"),
                "",
                |s| &mut s.keep_awake,
            ));
        }
        v.push(row(
            "Discord",
            t!(
                "Üye listesinde sanatçı ve şarkı, profilinde RustCloud kartı görünür.",
                "The member list shows the artist and song, your profile the RustCloud card."
            ),
            |a, ui| {
                if Discord::available() && toggle(ui, &mut a.settings.discord).changed() {
                    a.save_settings();
                    if !a.settings.discord {
                        a.discord.set(None);
                        a.discord_key = None;
                    }
                }
            },
        ));
        v.push(wide(
            t!("Mini oynatıcının derisi", "Mini player skin"),
            t!(
                "Klasik Winamp 2 derileriyle giyinir. İndirdiğin .wsz dosyasını bu pencereye bırakman yeter; sağ tıkla boyunu değiştir, ekolayzeri ve sırayı aç.",
                "Wears classic Winamp 2 skins. Just drop a .wsz file on this window; right-click it to change the size or show the equalizer and the queue."
            ),
            |a, ui| a.skin_cards(ui),
        ));
        v.push(row(
            t!("Mini oynatıcı", "Mini player"),
            t!(
                "Küçük pencere (Ctrl+M); açıkken diğer pencerelerin üstünde dursun.",
                "A small window (Ctrl+M); keep it above other windows."
            ),
            |a, ui| {
                if toggle(ui, &mut a.settings.mini_on_top).changed() {
                    a.save_settings();
                }
                if widgets::pill(ui, t!("Aç", "Open"), false).clicked() {
                    a.set_mini(true);
                }
            },
        ));
        v.push(row(
            t!("Köşe hapı (Ctrl+Shift+M)", "Corner pill (Ctrl+Shift+M)"),
            t!(
                "Ekranın köşesinde duran küçücük oynatıcı; çalan söz satırını da gösterir. Sürükleyip başka köşeye bırakabilirsin.",
                "A tiny player in the corner of the screen that also shows the current lyric. Drag it to another corner."
            ),
            |a, ui| {
                if toggle(ui, &mut a.settings.pill_lyrics)
                    .on_hover_text(t!("Söz satırını göster", "Show the lyric line"))
                    .changed()
                {
                    a.save_settings();
                }
                if widgets::pill(ui, t!("Aç", "Open"), false).clicked() {
                    a.set_pill(true);
                }
            },
        ));
        v
    }

    fn rows_connections(&self) -> Vec<Row> {
        let mut v = Vec::new();
        match &self.me {
            Some(me) => v.push(row(
                &tf!("SoundCloud: {}", "SoundCloud: {}", me.username),
                &tf!(
                    "{} takipçi · {} takip. Anahtar yalnızca bu bilgisayarda saklanır.",
                    "{} followers · {} following. The token is stored only on this computer.",
                    crate::util::fmt_count(me.followers_count.unwrap_or(0)),
                    crate::util::fmt_count(me.followings_count.unwrap_or(0))
                ),
                |a, ui| {
                    if widgets::pill(ui, t!("Oturumu kapat", "Sign out"), false).clicked() {
                        a.logout();
                    }
                },
            )),
            None => v.push(row(
                t!("SoundCloud hesabı (isteğe bağlı)", "SoundCloud account (optional)"),
                t!("Bağlamadan her şey çalışır. Bağlarsan hesabındaki beğeniler, playlist'ler ve akış da gelir.", "Everything works without it. Connecting adds your account's likes, playlists and feed."),
                |a, ui| {
                    if widgets::pill(ui, t!("Bağla", "Connect"), false).clicked() {
                        a.login_open = true;
                    }
                },
            )),
        }
        v.push(row(
            t!("Telefon, parti ve yayın kartı", "Phone, party and stream card"),
            t!(
                "Karekodu okutunca telefonun kumanda olur; misafirler şarkı ekler, OBS'de çalan şarkı görünür.",
                "Scan a code to control RustCloud from your phone, let guests add songs, or show the track in OBS."
            ),
            |a, ui| {
                if widgets::pill(ui, t!("Aç", "Open"), false).clicked() {
                    a.open_phone(0);
                }
            },
        ));
        if self.settings.lastfm_session.is_empty() {
            v.push(row(
                t!("Last.fm API anahtarı", "Last.fm API key"),
                t!(
                    "last.fm/api/account/create sayfasından ücretsiz al, iki anahtarı yapıştır.",
                    "Get one free at last.fm/api/account/create and paste both keys."
                ),
                |a, ui| {
                    if widgets::pill(ui, t!("Al", "Get"), false).clicked() {
                        link(ui, "https://www.last.fm/api/account/create");
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut a.settings.lastfm_secret)
                            .password(true)
                            .margin(vec2(8.0, 6.0))
                            .hint_text(t!("Gizli anahtar", "Shared secret"))
                            .desired_width(110.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut a.settings.lastfm_key)
                            .margin(vec2(8.0, 6.0))
                            .hint_text(t!("API anahtarı", "API key"))
                            .desired_width(110.0),
                    );
                },
            ));
            v.push(row(
                t!("Last.fm'e işle (scrobble)", "Scrobble to Last.fm"),
                t!(
                    "Bağlan'a bas, tarayıcıda izin ver, sonra Onayladım'a bas.",
                    "Press Connect, allow it in the browser, then press I've allowed it."
                ),
                |a, ui| {
                    if a.lastfm_busy {
                        ui.spinner();
                    } else if a.lastfm_token.is_some() {
                        if widgets::pill(ui, t!("Onayladım", "I've allowed it"), true).clicked() {
                            a.lastfm_finish();
                        }
                    } else if widgets::pill(ui, t!("Bağlan", "Connect"), true).clicked() {
                        a.lastfm_connect();
                    }
                },
            ));
        } else {
            v.push(row(
                &tf!("Last.fm: {}", "Last.fm: {}", self.settings.lastfm_user),
                t!(
                    "Yarısı ya da 4 dakikası dinlenen parçalar profiline işlenir (scrobble).",
                    "Tracks you play past half (or 4 minutes) are scrobbled."
                ),
                |a, ui| {
                    if widgets::pill(ui, t!("Bağlantıyı kes", "Disconnect"), false).clicked() {
                        a.lastfm_disconnect();
                    }
                    if widgets::pill(ui, t!("Profil", "Profile"), false).clicked() {
                        link(
                            ui,
                            &format!("https://www.last.fm/user/{}", a.settings.lastfm_user),
                        );
                    }
                    if toggle(ui, &mut a.settings.lastfm_on).changed() {
                        a.save_settings();
                    }
                },
            ));
        }
        let lb = self.settings.listenbrainz_user.clone();
        v.push(if lb.is_empty() {
            row(
                "ListenBrainz",
                t!(
                    "listenbrainz.org/settings sayfasındaki anahtarını yapıştır (scrobble).",
                    "Paste your token from listenbrainz.org/settings (scrobble)."
                ),
                |a, ui| {
                    if a.lastfm_busy {
                        ui.spinner();
                    } else if widgets::pill(ui, t!("Bağlan", "Connect"), true).clicked() {
                        a.listenbrainz_connect();
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut a.settings.listenbrainz_token)
                            .password(true)
                            .margin(vec2(8.0, 6.0))
                            .hint_text(t!("Kullanıcı anahtarı", "User token"))
                            .desired_width(190.0),
                    );
                },
            )
        } else {
            row(
                &tf!("ListenBrainz: {}", "ListenBrainz: {}", lb),
                t!(
                    "Dinlediklerin profiline işlenir (scrobble).",
                    "Your listens are submitted (scrobble)."
                ),
                |a, ui| {
                    if widgets::pill(ui, t!("Bağlantıyı kes", "Disconnect"), false).clicked() {
                        a.settings.listenbrainz_user.clear();
                        a.settings.listenbrainz_token.clear();
                        a.save_settings();
                    }
                    if toggle(ui, &mut a.settings.listenbrainz_on).changed() {
                        a.save_settings();
                    }
                },
            )
        });
        v.push(row(
            t!("Birlikte dinle", "Listen together"),
            t!(
                "Aynı ağdaki ya da VPN'deki arkadaşlarınla aynı anda dinle.",
                "Listen at the same moment with friends on your network or VPN."
            ),
            |a, ui| {
                if widgets::pill(ui, t!("Aç", "Open"), false).clicked() {
                    a.jam.open = true;
                }
            },
        ));
        v.push(row(
            t!("Vekil sunucu (proxy)", "Proxy"),
            t!(
                "http://… ya da socks5://…; boş = doğrudan. Yeniden başlatınca uygulanır.",
                "http://… or socks5://…; empty = direct. Applies after a restart."
            ),
            |a, ui| {
                let e = ui.add(
                    egui::TextEdit::singleline(&mut a.settings.proxy)
                        .margin(vec2(8.0, 6.0))
                        .hint_text("socks5://127.0.0.1:1080")
                        .desired_width(230.0),
                );
                if e.lost_focus() {
                    a.save_settings();
                }
            },
        ));
        v
    }

    fn rows_about(&self) -> Vec<Row> {
        let status = match &self.update {
            Some(_) => self.update_label(false).unwrap_or_default(),
            None if self.update_checking => t!("Denetleniyor…", "Checking…").to_owned(),
            None => format!("RustCloud {}", env!("APP_VERSION")),
        };
        vec![
            switch(
                t!("Otomatik güncelleme denetimi", "Automatic update checks"),
                t!(
                    "Açılışta yeni sürüm var mı bak.",
                    "Look for a new version at startup."
                ),
                |s| &mut s.auto_update,
            ),
            row(
                t!("Güncellemeleri denetle", "Check for updates"),
                &status,
                |a, ui| {
                    if a.update.is_some() {
                        let label = if a.update_ready.is_some() {
                            t!("Yeniden başlat", "Restart")
                        } else {
                            t!("Güncelle", "Update")
                        };
                        if a.update_progress.is_none() && widgets::pill(ui, label, true).clicked() {
                            a.start_update();
                        }
                    }
                    if widgets::pill(ui, t!("Şimdi denetle", "Check now"), false).clicked() {
                        a.check_update();
                    }
                },
            ),
            row(
                &format!("RustCloud {}", env!("APP_VERSION")),
                t!(
                    "Resmi olmayan, hafif SoundCloud istemcisi. SoundCloud ile bağlantılı değildir.",
                    "An unofficial, lightweight SoundCloud client. Not affiliated with SoundCloud."
                ),
                |a, ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if widgets::pill(ui, t!("Kaynak kodu", "Source"), false).clicked() {
                        link(ui, "https://github.com/pirtik-sketch/RustCloud");
                    }
                    if widgets::pill(ui, t!("Neler yeni", "What's new"), false).clicked() {
                        a.open_whats_new();
                    }
                    if widgets::pill(ui, t!("Sürüm notları", "Release notes"), false).clicked() {
                        link(ui, "https://github.com/pirtik-sketch/RustCloud/releases");
                    }
                    if widgets::pill(ui, t!("Kısayollar", "Shortcuts"), false).clicked() {
                        a.shortcuts_open = true;
                    }
                },
            ),
        ]
    }

    pub(super) fn login_window(&mut self, ctx: &egui::Context) {
        if !self.login_open {
            return;
        }
        let p = theme::p();
        let mut open = true;
        egui::Window::new(t!("SoundCloud hesabını bağla", "Connect your SoundCloud account"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(t!(
                        "İsteğe bağlı: hesapsız da her şey çalışır. Bağlarsan beğenilerin, playlist'lerin ve akışın gelir.",
                        "Optional: everything works without an account. Connecting brings your likes, playlists and feed."
                    ))
                    .color(p.text),
                );
                ui.label(
                    RichText::new(t!(
                        "Tarayıcındaki oturumla bağlanılır:",
                        "It uses the session from your browser:"
                    ))
                    .size(13.0)
                    .color(p.secondary),
                );
                ui.add_space(6.0);
                const STEPS_TR: [&str; 5] = [
                    "1. Tarayıcıda soundcloud.com'a giriş yap.",
                    "2. F12 → Network (Ağ) sekmesi → filtreye api-v2 yaz → F5 ile yenile.",
                    "3. Bir satıra tıkla → Headers → Request Headers.",
                    "4. authorization değerini kopyala (OAuth 2-... ile başlar).",
                    "5. Aşağıya yapıştır.",
                ];
                const STEPS_EN: [&str; 5] = [
                    "1. Sign in to soundcloud.com in your browser.",
                    "2. F12 → Network tab → type api-v2 in the filter → reload with F5.",
                    "3. Click any request → Headers → Request Headers.",
                    "4. Copy the authorization value (starts with OAuth 2-...).",
                    "5. Paste it below.",
                ];
                for step in if i18n::en() { STEPS_EN } else { STEPS_TR } {
                    ui.label(RichText::new(step).size(13.0).color(p.secondary));
                }
                ui.add_space(8.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.login_input)
                        .password(true)
                        .hint_text("OAuth 2-xxxxxx-xxxxxxxxx-xxxxxxxxxxxx")
                        .desired_width(f32::INFINITY)
                        .margin(vec2(10.0, 8.0)),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if (widgets::pill(ui, t!("Giriş yap", "Sign in"), true).clicked() || enter) && !self.login_busy {
                        self.submit_login();
                    }
                    if self.login_busy {
                        ui.spinner();
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t!(
                        "Anahtar sadece bu bilgisayarda saklanır. Hesabına tam erişim verir, kimseyle paylaşma. Çıkış yapınca silinir.",
                        "The token is stored only on this computer. It grants full access to your account, so don't share it. Signing out deletes it."
                    ))
                    .size(12.0)
                    .color(p.secondary),
                );
            });
        if !open {
            self.login_open = false;
        }
    }

    pub(super) fn shortcuts_window(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_open {
            return;
        }
        let p = theme::p();
        let mut open = true;
        egui::Window::new(t!("Klavye kısayolları", "Keyboard shortcuts"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                let rows: [(&str, &str, &str); 32] = [
                    (
                        "Ctrl + K",
                        "Komut paleti: her şeyi ara",
                        "Command palette: find anything",
                    ),
                    (
                        "Ctrl + D",
                        "Çalanı listeme ekle",
                        "Add the playing track to my list",
                    ),
                    ("Ctrl + H", "Çalanı beğen", "Like the playing track"),
                    ("Ctrl + E", "Ekolayzer", "Equalizer"),
                    ("Ctrl + T", "Şarkı sözleri", "Lyrics"),
                    ("Ctrl + P", "Şimdi çalan ekranı", "Now playing screen"),
                    ("F11", "Tam ekran", "Full screen"),
                    ("Space", "Oynat / duraklat", "Play / pause"),
                    ("← / →", "10 sn geri / ileri", "Seek 10 s back / forward"),
                    (
                        "Shift + ← / →",
                        "Sette bölüm atla, yoksa 30 sn",
                        "Skip chapters in a set, else 30 s",
                    ),
                    ("Ctrl + ← / →", "Önceki / sonraki parça", "Previous / next track"),
                    ("Ctrl + ↑ / ↓", "Sesi aç / kıs", "Volume up / down"),
                    ("Ctrl + S", "Karıştır", "Shuffle"),
                    ("Ctrl + R", "Tekrar modu", "Repeat mode"),
                    ("Ctrl + B", "A-B tekrar: A, B, kapat", "A-B repeat: A, B, off"),
                    ("Ctrl + Q", "Sıradaki", "Up next"),
                    ("Ctrl + O", "Sıradaki ses çıkışı", "Next audio output"),
                    ("Ctrl + M", "Mini oynatıcı", "Mini player"),
                    ("Ctrl + Shift + M", "Köşe hapı", "Corner pill"),
                    (
                        "/",
                        "Aramaya git (Ctrl + L, Ctrl + F de)",
                        "Focus search (Ctrl + L, Ctrl + F too)",
                    ),
                    ("Ctrl + ,", "Ayarlar", "Settings"),
                    (
                        "Alt + ← / →",
                        "Geri / ileri (farenin yan tuşları da)",
                        "Back / forward (mouse side buttons too)",
                    ),
                    ("F5", "Yenile", "Refresh"),
                    ("Ctrl + + / −", "Arayüzü büyüt / küçült", "Zoom in / out"),
                    (
                        t!("Ctrl / Shift + tık", "Ctrl / Shift + click"),
                        "Listede birden çok şarkı seç",
                        "Select several songs in a playlist",
                    ),
                    (
                        "Ctrl + A / Delete",
                        "Listede hepsini seç / seçileni çıkar",
                        "Select all / remove the selected",
                    ),
                    (
                        "Ctrl + C / X / V",
                        "Şarkıları kopyala, kes, yapıştır",
                        "Copy, cut and paste songs",
                    ),
                    (
                        "Ctrl + C",
                        "Seçim yoksa çalanın bağlantısı",
                        "Link of the playing song (nothing selected)",
                    ),
                    (
                        "Ctrl + Shift + C",
                        "Çalanın adını kopyala",
                        "Copy the playing song's name",
                    ),
                    (
                        "1–4, Enter, ← / →",
                        "Bilmecede cevap, sıradaki, önceki sorular",
                        "Quiz: answer, next, earlier questions",
                    ),
                    (t!("Sağ tık", "Right-click"), "Parça menüsü", "Track menu"),
                    (
                        t!("Alt + üstüne gel", "Alt + hover"),
                        "Şarkının en güzel yerini dinle",
                        "Hear the best part of a song",
                    ),
                ];
                let half = rows.len().div_ceil(2);
                ui.horizontal_top(|ui| {
                    for (k, part) in rows.chunks(half).enumerate() {
                        if k > 0 {
                            ui.add_space(28.0);
                        }
                        egui::Grid::new(("keys", k))
                            .num_columns(2)
                            .spacing(vec2(20.0, 9.0))
                            .show(ui, |ui| {
                                for (key, tr, en) in part {
                                    ui.label(RichText::new(*key).font(theme::bold(13.0)).color(p.text));
                                    ui.label(
                                        RichText::new(if i18n::en() { *en } else { *tr }).color(p.secondary),
                                    );
                                    ui.end_row();
                                }
                            });
                    }
                });
            });
        if !open {
            self.shortcuts_open = false;
        }
    }
}

/// Ses çıkışları; sayfa açıkken bir kez sorulur
fn devices(ui: &egui::Ui) -> Vec<String> {
    let id = egui::Id::new("devices");
    let list: Vec<String> = ui
        .data(|d| d.get_temp(id))
        .unwrap_or_else(crate::player::output_devices);
    ui.data_mut(|d| d.insert_temp(id, list.clone()));
    list
}

fn theme_label(t: ThemePref) -> &'static str {
    match t {
        ThemePref::System => t!("Sistemi izle", "Follow system"),
        ThemePref::Dark => t!("Koyu", "Dark"),
        ThemePref::Light => t!("Açık", "Light"),
    }
}

fn start_label(s: StartPage) -> &'static str {
    match s {
        StartPage::Home => t!("Ana Sayfa", "Home"),
        StartPage::Feed => t!("Akış", "Feed"),
        StartPage::Library => t!("Kitaplık", "Library"),
        StartPage::Likes => t!("Beğeniler", "Likes"),
        StartPage::Lists => t!("Listelerim", "My playlists"),
    }
}

fn viz_label(v: BarViz) -> &'static str {
    match v {
        BarViz::Off => t!("Kapalı", "Off"),
        BarViz::Spectrum => t!("Spektrum", "Spectrum"),
        BarViz::Wave => t!("Dalga", "Waveform"),
    }
}

fn lang_label(l: LangPref) -> &'static str {
    match l {
        LangPref::System => t!("Sistem dili", "System language"),
        LangPref::Turkish => "Türkçe",
        LangPref::English => "English",
    }
}

fn autostart_label(a: Autostart) -> &'static str {
    match a {
        Autostart::Off => t!("Kapalı", "Off"),
        Autostart::Window => t!("Pencereyle", "With the window"),
        Autostart::Tray => t!("Tepside", "In the tray"),
    }
}
