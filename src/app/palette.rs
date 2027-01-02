//! Rust, app/palette.rs, komut paleti (Ctrl+K) — sayfalar, işlemler, listeler ve arama tek kutuda; Enter ilk sonucu çalıştırır

use super::airpanel::air_icon;
use super::eqpanel::SoundTab;
use super::explore::Fun;
use super::now::NowTab;
use super::widgets;
use super::{App, LibTab, Sleep};
use crate::ambience::Air;
use crate::icons::{self, Icon};
use crate::lyrics::norm;
use crate::settings::NowLook;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Id, Rect, Sense};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Palette {
    q: String,
    sel: usize,
    fresh: bool,
}

#[derive(Clone)]
pub(super) enum Cmd {
    Home,
    Feed,
    Lib(LibTab),
    Settings(&'static str),
    Stats,
    Visualizer,
    Shortcuts,
    Now(NowTab),
    Sound(SoundTab),
    Toggle,
    Next,
    Prev,
    Shuffle,
    Smart,
    Repeat,
    LoopAb,
    Like,
    Quick,
    Pick,
    Radio,
    OpenTrack,
    Mini,
    Queue,
    Sleep(u64),
    Import,
    Backup,
    Jam,
    Refresh,
    Preset(u8),
    OpenList(u64),
    PlayList(u64),
    Search(String),
    Theme(String),
    Chapter(bool),
    Flow,
    Karaoke,
    Pill,
    Recap,
    AutoDj,
    NewYear,
    Air(Air),
    AddFolder,
    Alarm,
    News,
    Phones,
    Translate,
    Output,
    OwnSound,
    Quiz,
    Look(NowLook),
    Phone(usize),
    /// Keşfet'teki kartlardan biri
    Fun(Fun),
    Explore,
    /// YouTube Music'e ya da SoundCloud'a geç
    Tube(bool),
    /// çalan için paylaşım kartı, not
    Share,
    Note,
    /// kendini yenileyen yeni liste
    Rule,
}

/// Sorguya göre sıralama puanı: baştan eşleşme > kelime başı > içinde geçme; tüm kelimeler geçmeli
fn rank(name: &str, extra: &str, q: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(0);
    }
    let hay = format!("{} {}", norm(name), norm(extra));
    let mut score = 0;
    for w in q.split(' ') {
        if hay.starts_with(w) {
            score += 30;
        } else if hay.contains(&format!(" {w}")) {
            score += 20;
        } else if hay.contains(w) {
            score += 8;
        } else {
            return None;
        }
    }
    Some(score - (hay.len() / 12) as i32)
}

impl App {
    pub(super) fn open_palette(&mut self) {
        self.palette = Some(Palette {
            fresh: true,
            ..Default::default()
        });
    }

    fn commands(&self) -> Vec<(Icon, String, &'static str, Cmd)> {
        let mut v: Vec<(Icon, String, &'static str, Cmd)> = Vec::new();
        let mut add =
            |icon: Icon, name: &str, extra: &'static str, c: Cmd| v.push((icon, name.to_owned(), extra, c));
        if self.current().is_some() {
            add(
                Icon::Play,
                t!("Oynat / duraklat", "Play / pause"),
                "play pause",
                Cmd::Toggle,
            );
            add(
                Icon::Next,
                t!("Sonraki parça", "Next track"),
                "atla skip",
                Cmd::Next,
            );
            add(
                Icon::Prev,
                t!("Önceki parça", "Previous track"),
                "geri",
                Cmd::Prev,
            );
            add(
                Icon::Plus,
                t!("Çalanı listeme ekle", "Add the playing track to my list"),
                "ctrl d kaydet save",
                Cmd::Quick,
            );
            add(
                Icon::Library,
                t!("Çalanı şu listelere ekle…", "Add the playing track to…"),
                "liste playlist",
                Cmd::Pick,
            );
            add(
                Icon::Heart,
                t!("Çalanı beğen", "Like the playing track"),
                "kalp favori",
                Cmd::Like,
            );
            add(
                Icon::Lyrics,
                t!("Şarkı sözleri", "Lyrics"),
                "soz karaoke",
                Cmd::Now(NowTab::Lyrics),
            );
            add(
                Icon::Radio,
                t!("Çalandan radyo başlat", "Start radio from this track"),
                "benzer similar",
                Cmd::Radio,
            );
            add(
                Icon::Comment,
                t!("Çalanın yorumları", "Comments on this track"),
                "",
                Cmd::Now(NowTab::Comments),
            );
            add(
                Icon::Repost,
                t!(
                    "Diğer hâlleri: slowed, remix, canlı",
                    "Other versions: slowed, remix, live"
                ),
                "versions sped up akustik acoustic cover enstrümantal instrumental",
                Cmd::Now(NowTab::Versions),
            );
            add(
                Icon::Info,
                t!("Çalanın sayfası", "Page of the playing track"),
                "",
                Cmd::OpenTrack,
            );
            add(
                Icon::Picture,
                t!(
                    "Çalandan paylaşım kartı yap",
                    "Make a share card of the playing track"
                ),
                "resim hikaye kare instagram story image share",
                Cmd::Share,
            );
            add(
                Icon::Pencil,
                t!("Çalana not yaz", "Write a note on the playing track"),
                "sticker etiket ani note",
                Cmd::Note,
            );
            add(
                Icon::Pin,
                if self.has_own_sound() {
                    t!("Bu şarkının özel sesini unut", "Forget this song's own sound")
                } else {
                    t!("Bu şarkı hep böyle çalsın", "Always play this song like this")
                },
                "ozel ses hiz ekolayzer hatirla remember speed",
                Cmd::OwnSound,
            );
            add(
                Icon::Repeat,
                t!("A-B tekrar", "A-B repeat"),
                "dongu loop ctrl b",
                Cmd::LoopAb,
            );
        }
        add(Icon::Home, t!("Ana Sayfa", "Home"), "", Cmd::Home);
        add(
            Icon::Sparkle,
            t!("Keşfet", "Discover"),
            "oyun games explore",
            Cmd::Explore,
        );
        if self.settings.tube {
            add(
                Icon::Viz,
                t!("SoundCloud'a geç", "Switch to SoundCloud"),
                "youtube music",
                Cmd::Tube(false),
            );
        } else {
            add(
                Icon::Play,
                t!("YouTube Music'e geç", "Switch to YouTube Music"),
                "soundcloud yt video",
                Cmd::Tube(true),
            );
        }
        add(
            Icon::Refresh,
            t!("Kendini yenileyen liste yap", "Make a self-refreshing playlist"),
            "akilli kural en cok dinlenen smart rule",
            Cmd::Rule,
        );
        add(
            Icon::Mini,
            t!("Mini oynatıcının derisi", "Mini player skin"),
            "winamp wsz klasik classic tema",
            Cmd::Settings(t!("derisi", "player skin")),
        );
        add(Icon::Feed, t!("Akış", "Feed"), "takip yeni", Cmd::Feed);
        add(
            Icon::Library,
            t!("Kitaplık", "Library"),
            "",
            Cmd::Lib(LibTab::Overview),
        );
        add(Icon::Heart, t!("Beğeniler", "Likes"), "", Cmd::Lib(LibTab::Likes));
        add(
            Icon::Library,
            t!("Listelerim", "My playlists"),
            "yerel local",
            Cmd::Lib(LibTab::Local),
        );
        add(
            Icon::People,
            t!("Takip edilenler", "Following"),
            "",
            Cmd::Lib(LibTab::Following),
        );
        add(
            Icon::Folder,
            t!("Dosyalarım", "My files"),
            "bilgisayar klasor mp3 flac yerel local",
            Cmd::Lib(LibTab::Files),
        );
        add(
            Icon::Folder,
            t!("Müzik klasörü ekle", "Add a music folder"),
            "bilgisayar dosya mp3 flac yerel local",
            Cmd::AddFolder,
        );
        add(
            Icon::Download,
            t!("Çevrimdışı parçalar", "Offline tracks"),
            "indir download",
            Cmd::Lib(LibTab::Offline),
        );
        add(
            Icon::Clock,
            t!("Geçmiş", "History"),
            "",
            Cmd::Lib(LibTab::History),
        );
        for (f, icon, name, extra) in [
            (
                Fun::Swipe,
                Icon::Sparkle,
                t!("Kaydırarak keşfet", "Swipe to discover"),
                "yeni sarki begen gec tinder",
            ),
            (
                Fun::Hear,
                Icon::Hear,
                t!("Bu çalan ne?", "What's playing?"),
                "sarki tani bul shazam recognise name song",
            ),
            (
                Fun::Find,
                Icon::Search,
                t!("Küçük arama kutusu", "Small search box"),
                "her yerden ara anywhere quick",
            ),
            (
                Fun::Line,
                Icon::Lyrics,
                t!("Sözü tamamla", "Finish the lyric"),
                "oyun bilmece soz quiz game",
            ),
            (
                Fun::Race,
                Icon::People,
                t!("Telefonlarla yarış", "Race on phones"),
                "oyun bilmece arkadas quiz game friends kahoot",
            ),
            (
                Fun::Story,
                Icon::Trophy,
                t!("Anıların ve rozetlerin", "Your memories and badges"),
                "gecen yil bugun ilk dinleme rozet on this day",
            ),
            (
                Fun::Focus,
                Icon::Clock,
                t!("Odaklan", "Focus"),
                "pomodoro calisma ders mola work study timer",
            ),
            (
                Fun::Sleep,
                Icon::Moon,
                t!("Uykuya dal", "Fall asleep"),
                "uyku zamanlayici gece sleep night",
            ),
            (
                Fun::Scene,
                Icon::Picture,
                t!("Sahneyi aç", "Open the scene"),
                "bosta ekran koruyucu saat idle screensaver clock",
            ),
        ] {
            add(icon, name, extra, Cmd::Fun(f));
        }
        add(
            Icon::Sliders,
            t!("Ekolayzer", "Equalizer"),
            "eq bas tiz bass ses",
            Cmd::Sound(SoundTab::Eq),
        );
        add(
            Icon::Headphones,
            t!("Kulaklığını seç", "Pick your headphones"),
            "duzeltme model autoeq headphones headset correction",
            Cmd::Phones,
        );
        add(
            Icon::Lyrics,
            if self.settings.lyrics_translate {
                t!("Söz çevirisini kapat", "Turn off lyrics translation")
            } else {
                t!("Sözlerin altında Türkçesi", "Translate lyrics to English")
            },
            "ceviri cevir soz translate",
            Cmd::Translate,
        );
        add(
            Icon::Bolt,
            t!("Hız ve efektler", "Speed and effects"),
            "nightcore slowed reverb 8d ton pitch vokal",
            Cmd::Sound(SoundTab::Fx),
        );
        add(
            Icon::Drop,
            t!("Ortam sesleri", "Ambience"),
            "yagmur somine ruzgar deniz gece plak rain fire",
            Cmd::Sound(SoundTab::Air),
        );
        for a in Air::ALL {
            let name = if self.air_plays(a) {
                tf!("Ortam: {} kapat", "Ambience: {} off", a.name())
            } else {
                tf!("Ortam: {} aç", "Ambience: {} on", a.name())
            };
            add(air_icon(a), &name, "ses arka plan", Cmd::Air(a));
        }
        for (k, name) in [
            (0u8, t!("Efekt: normal", "Effect: normal")),
            (1, "Slowed + reverb"),
            (2, "Nightcore"),
            (3, t!("8D ses", "8D audio")),
        ] {
            add(Icon::Bolt, name, "efekt effect", Cmd::Preset(k));
        }
        add(Icon::Shuffle, t!("Karıştır", "Shuffle"), "", Cmd::Shuffle);
        add(
            Icon::Sparkle,
            t!("Akıllı karıştırma", "Smart shuffle"),
            "benzer",
            Cmd::Smart,
        );
        add(Icon::Repeat, t!("Tekrar modu", "Repeat mode"), "", Cmd::Repeat);
        add(
            Icon::Queue,
            t!("Sıradaki paneli", "Queue panel"),
            "sira queue",
            Cmd::Queue,
        );
        add(Icon::Mini, t!("Mini oynatıcı", "Mini player"), "", Cmd::Mini);
        add(
            Icon::Viz,
            t!("Görselleştirici", "Visualizer"),
            "spektrum",
            Cmd::Visualizer,
        );
        add(
            Icon::Alarm,
            t!("Müzikle uyan", "Wake up to music"),
            "alarm calar saat uyandir sabah",
            Cmd::Alarm,
        );
        for m in [15u64, 30, 60] {
            add(
                Icon::Moon,
                &tf!("Uyku: {} dakika", "Sleep in {} minutes", m),
                "zamanlayici timer",
                Cmd::Sleep(m),
            );
        }
        if self.sleep != Sleep::Off {
            add(
                Icon::Moon,
                t!("Uyku zamanlayıcısını kapat", "Turn off the sleep timer"),
                "",
                Cmd::Sleep(0),
            );
        }
        let dj = if self.settings.auto_dj {
            t!("Otomatik DJ'yi kapat", "Turn off auto DJ")
        } else {
            t!("Otomatik DJ'yi aç", "Turn on auto DJ")
        };
        add(Icon::Dj, dj, "gecis crossfade mix bpm vurus beat", Cmd::AutoDj);
        add(
            Icon::Pill,
            t!("Köşe hapı", "Corner pill"),
            "mini kucuk uste pill",
            Cmd::Pill,
        );
        add(Icon::Mic, "Karaoke", "sarki soyle sing vokal", Cmd::Karaoke);
        if self.has_chapters() {
            add(
                Icon::Queue,
                t!("Setin bölümleri", "Chapters of this set"),
                "tracklist liste",
                Cmd::Now(NowTab::Set),
            );
            add(
                Icon::Next,
                t!("Sonraki bölüm", "Next chapter"),
                "set",
                Cmd::Chapter(true),
            );
            add(
                Icon::Prev,
                t!("Önceki bölüm", "Previous chapter"),
                "set",
                Cmd::Chapter(false),
            );
        }
        add(
            Icon::Comment,
            t!("Akan yorumlar: aç / kapat", "Flowing comments: on / off"),
            "comment",
            Cmd::Flow,
        );
        add(
            Icon::Import,
            t!(
                "Spotify / YouTube / CSV'den aktar",
                "Import from Spotify / YouTube / CSV"
            ),
            "ice aktar",
            Cmd::Import,
        );
        add(
            Icon::Download,
            t!("Listelerimi yedekle", "Back up my playlists"),
            "yedek backup disa aktar",
            Cmd::Backup,
        );
        add(
            Icon::People,
            t!("Birlikte dinle", "Listen together"),
            "jam arkadas",
            Cmd::Jam,
        );
        add(
            Icon::Phone,
            t!("Telefondan kumanda", "Phone remote"),
            "karekod qr mobil uzaktan remote",
            Cmd::Phone(0),
        );
        add(
            Icon::People,
            t!("Parti modu", "Party mode"),
            "misafir karekod qr guests",
            Cmd::Phone(1),
        );
        add(
            Icon::Speaker,
            t!("Yayın kartı (OBS)", "Stream card (OBS)"),
            "twitch yayin simdi caliyor now playing overlay",
            Cmd::Phone(2),
        );
        add(Icon::Viz, t!("İstatistiklerin", "Your stats"), "", Cmd::Stats);
        add(
            Icon::Quiz,
            t!("Şarkı bilmece", "Name that song"),
            "bilmece oyun tahmin quiz game guess heardle",
            Cmd::Quiz,
        );
        add(
            Icon::Sparkle,
            t!("Yılın özeti", "Year in review"),
            "2026 recap wrapped",
            Cmd::Recap,
        );
        add(
            Icon::Sparkle,
            t!("Yılbaşı gösterisi", "New Year fireworks"),
            "yilbasi new year mutlu yillar havai fisek party",
            Cmd::NewYear,
        );
        add(
            Icon::Refresh,
            t!("Önerileri yenile", "Refresh suggestions"),
            "f5",
            Cmd::Refresh,
        );
        add(Icon::Gear, t!("Ayarlar", "Settings"), "", Cmd::Settings(""));
        add(
            Icon::Palette,
            t!("Görünüm ayarları", "Appearance settings"),
            "tema renk theme colour",
            Cmd::Settings("t"),
        );
        add(
            Icon::Speaker,
            t!("Ses çıkışı", "Audio output"),
            "cihaz kulaklik device headphones",
            Cmd::Settings("d"),
        );
        for l in super::looks::LOOKS {
            let name = tf!("Şimdi çalıyor: {}", "Now playing: {}", super::looks::look_name(l));
            add(
                Icon::Expand,
                &name,
                "gorunum plak poster kapak sozler vinyl record look",
                Cmd::Look(l),
            );
        }
        add(
            Icon::Speaker,
            t!("Sıradaki ses çıkışına geç", "Switch to the next audio output"),
            "ctrl o cihaz kulaklik hoparlor device headphones speakers",
            Cmd::Output,
        );
        add(
            Icon::Keyboard,
            t!("Klavye kısayolları", "Keyboard shortcuts"),
            "",
            Cmd::Shortcuts,
        );
        add(
            Icon::Sparkle,
            t!("Neler yeni", "What's new"),
            "yenilik surum news version",
            Cmd::News,
        );
        for (look, name) in self.theme_names() {
            v.push((
                Icon::Palette,
                tf!("Tema: {}", "Theme: {}", name),
                "renk görünüm colour",
                Cmd::Theme(look),
            ));
        }
        for l in &self.locals {
            v.push((
                Icon::Library,
                l.name.clone(),
                "liste playlist",
                Cmd::OpenList(l.id),
            ));
            v.push((
                Icon::Play,
                tf!("“{}” listesini çal", "Play “{}”", l.name),
                "liste playlist",
                Cmd::PlayList(l.id),
            ));
        }
        v
    }

    pub(super) fn palette_window(&mut self, ctx: &egui::Context) {
        let Some(mut pal) = self.palette.take() else {
            return;
        };
        let p = theme::p();
        let screen = ctx.screen_rect();
        let w = 560.0f32.min(screen.width() - 60.0);
        let q = norm(&pal.q);
        let mut items: Vec<(i32, Icon, String, Cmd)> = self
            .commands()
            .into_iter()
            .filter_map(|(ic, n, x, c)| rank(&n, x, &q).map(|s| (s, ic, n, c)))
            .collect();
        items.sort_by_key(|x| std::cmp::Reverse(x.0));
        let raw = pal.q.trim().to_owned();
        if !raw.is_empty() {
            let s = (
                0,
                Icon::Search,
                tf!("SoundCloud'da ara: “{}”", "Search SoundCloud for “{}”", raw),
                Cmd::Search(raw),
            );
            // güçlü bir komut eşleşmesi yoksa arama en üstte
            let at = if items.first().is_some_and(|x| x.0 >= 16) {
                items.len().min(5)
            } else {
                0
            };
            items.insert(at, s);
        }
        items.truncate(40);
        let (up, down, enter, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let n = items.len().max(1);
        if down {
            pal.sel = (pal.sel + 1) % n;
        }
        if up {
            pal.sel = (pal.sel + n - 1) % n;
        }
        pal.sel = pal.sel.min(n - 1);
        let mut run = None;
        // arkayı hafifçe karart
        let dim = egui::Area::new(Id::new("palette_dim"))
            .fixed_pos(screen.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.painter()
                    .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(90));
                ui.allocate_rect(screen, Sense::click()).clicked()
            })
            .inner;
        egui::Area::new(Id::new("palette"))
            .fixed_pos(pos2(
                screen.center().x - w / 2.0,
                screen.top() + screen.height() * 0.14,
            ))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                widgets::popup_frame()
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(w - 20.0);
                        let e = ui.add(
                            egui::TextEdit::singleline(&mut pal.q)
                                .font(theme::regular(16.0))
                                .hint_text(t!(
                                    "Ne yapmak istersin? Sayfa, işlem, liste ya da şarkı…",
                                    "What do you want? A page, an action, a playlist, a song…"
                                ))
                                .margin(vec2(12.0, 10.0))
                                .desired_width(f32::INFINITY),
                        );
                        if pal.fresh || !e.has_focus() {
                            e.request_focus();
                        }
                        if e.changed() {
                            pal.sel = 0;
                        }
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical()
                            .id_salt("palette_list")
                            .max_height((screen.height() * 0.5).min(420.0))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for (k, (_, icon, name, cmd)) in items.iter().enumerate() {
                                    let (r, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 36.0),
                                        Sense::click(),
                                    );
                                    let sel = k == pal.sel;
                                    if sel || resp.hovered() {
                                        ui.painter().rect_filled(
                                            r,
                                            theme::r(3.0, 9.0),
                                            if sel { p.surface_hi } else { p.surface },
                                        );
                                    }
                                    if sel && (up || down) {
                                        resp.scroll_to_me(None);
                                    }
                                    icons::paint(
                                        ui.painter(),
                                        *icon,
                                        Rect::from_center_size(
                                            pos2(r.left() + 20.0, r.center().y),
                                            vec2(14.0, 14.0),
                                        ),
                                        if sel { p.accent } else { p.secondary },
                                    );
                                    let g = widgets::one_line(
                                        ui,
                                        name,
                                        theme::regular(14.0),
                                        p.text,
                                        r.width() - 60.0,
                                    );
                                    ui.painter().galley(
                                        pos2(r.left() + 42.0, r.center().y - g.size().y / 2.0),
                                        g,
                                        p.text,
                                    );
                                    if sel {
                                        ui.painter().text(
                                            pos2(r.right() - 12.0, r.center().y),
                                            Align2::RIGHT_CENTER,
                                            "Enter",
                                            theme::regular(11.0),
                                            p.secondary,
                                        );
                                    }
                                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        run = Some(cmd.clone());
                                    }
                                }
                            });
                    });
            });

        if enter && !pal.fresh {
            run = items.get(pal.sel).map(|x| x.3.clone());
        }
        pal.fresh = false;
        if let Some(c) = run {
            self.run_command(c);
        } else if !esc && !dim {
            self.palette = Some(pal);
        }
    }

    pub(super) fn run_command(&mut self, c: Cmd) {
        let playing = self.current().cloned();
        // sayfa açan komutlar tam ekran "şimdi çalıyor"un arkasında kalmasın
        if !matches!(
            c,
            Cmd::Toggle
                | Cmd::Next
                | Cmd::Prev
                | Cmd::Shuffle
                | Cmd::Smart
                | Cmd::Repeat
                | Cmd::Now(_)
                | Cmd::Sound(_)
                | Cmd::Theme(_)
                | Cmd::Chapter(_)
                | Cmd::Flow
                | Cmd::Karaoke
                | Cmd::Phones
                | Cmd::Translate
                | Cmd::Output
                | Cmd::OwnSound
                | Cmd::Look(_)
                | Cmd::Share
                | Cmd::Note
                | Cmd::Fun(Fun::Find | Fun::Scene)
        ) {
            self.close_now();
        }
        match c {
            Cmd::Share | Cmd::Note | Cmd::Now(NowTab::Versions) if playing.is_none() => {
                self.notify(t!("Önce bir şarkı çal", "Play a song first"), false)
            }
            Cmd::Home => self.go_home(),
            Cmd::Feed => self.open_feed(),
            Cmd::Lib(t) => self.open_lib_tab(t),
            Cmd::Settings(what) => {
                self.settings_filter = match what {
                    "t" => t!("görünüm", "appearance").to_owned(),
                    "d" => t!("ses çıkışı", "audio output").to_owned(),
                    what => what.to_owned(),
                };
                self.open_settings();
            }
            Cmd::Stats => self.open_stats(),
            Cmd::Quiz => self.open_quiz(),
            Cmd::Fun(f) => self.open_fun(f),
            Cmd::Explore => self.open_explore(),
            Cmd::Tube(on) if self.settings.tube == on => self.go_home(),
            Cmd::Tube(on) => self.set_tube(on),
            Cmd::Rule => self.open_rule(None),
            Cmd::Share => {
                if let Some(t) = playing {
                    self.open_share(&t);
                }
            }
            Cmd::Note => {
                if let Some(t) = playing {
                    self.edit_note(&t);
                }
            }
            Cmd::Phone(tab) => self.open_phone(tab),
            Cmd::Look(l) => {
                self.show_now();
                self.set_look(l);
            }
            Cmd::Visualizer => self.open_visualizer(),
            Cmd::Shortcuts => self.shortcuts_open = true,
            Cmd::Now(t) => self.open_now(t),
            Cmd::Sound(t) => self.sound = Some(t),
            Cmd::Toggle => self.toggle(),
            Cmd::Next => self.next(false),
            Cmd::Prev => self.prev(),
            Cmd::Shuffle => {
                let on = !self.shuffle;
                self.set_shuffle(on);
            }
            Cmd::Smart => {
                let on = !(self.shuffle && self.settings.smart_shuffle);
                self.set_smart_shuffle(on);
            }
            Cmd::Repeat => {
                self.repeat = self.repeat.cycle();
                self.save_settings();
            }
            Cmd::LoopAb => self.loop_step(),
            Cmd::Like => {
                if let Some(t) = playing {
                    self.toggle_like(&t);
                }
            }
            Cmd::Quick => {
                if let Some(t) = playing {
                    self.quick_add(t);
                }
            }
            Cmd::Pick => {
                if let Some(t) = playing {
                    self.open_picker(t);
                }
            }
            Cmd::Radio => {
                if let Some(t) = playing {
                    self.start_radio(t);
                }
            }
            Cmd::OpenTrack => {
                if let Some(t) = playing {
                    self.open_track(t);
                }
            }
            Cmd::Mini => self.set_mini(true),
            Cmd::Queue => self.queue_open = !self.queue_open,
            Cmd::Sleep(0) => self.sleep = Sleep::Off,
            Cmd::Sleep(m) => {
                self.sleep = Sleep::At(Instant::now() + Duration::from_secs(m * 60));
                self.notify(
                    tf!("{} dakika sonra duracak", "Will stop in {} minutes", m),
                    false,
                );
            }
            Cmd::Import => self.open_importer(String::new()),
            Cmd::Backup => self.export_backup(),
            Cmd::Jam => self.jam.open = true,
            Cmd::Refresh => self.refresh_home(),
            Cmd::Preset(k) => self.fx_preset(k),
            Cmd::OpenList(id) => self.open_local(id),
            Cmd::PlayList(id) => {
                let from = self.origin_list(id);
                self.refresh_rules(Some(id));
                self.play_list_from(self.list_tracks(id), 0, from);
            }
            Cmd::Search(q) => {
                self.query = q;
                self.submit_search();
            }
            Cmd::Theme(look) => self.use_theme(&look),
            Cmd::Chapter(forward) => {
                self.chapter_step(forward);
            }
            Cmd::Karaoke => self.open_karaoke(),
            Cmd::Pill => self.set_pill(true),
            Cmd::Recap => self.open_recap(None),
            Cmd::NewYear => self.rehearse_new_year(),
            Cmd::Air(a) => self.toggle_air(a),
            Cmd::Alarm => self.waker.open = true,
            Cmd::News => self.open_whats_new(),
            Cmd::Output => self.switch_output(),
            Cmd::OwnSound => {
                let on = !self.has_own_sound();
                self.set_own_sound(on);
                let msg = if on {
                    t!(
                        "Bu şarkı artık hep bu sesle çalacak",
                        "This song will always play with this sound"
                    )
                } else {
                    t!(
                        "Şarkı her zamanki sesinle çalıyor",
                        "The song is back to your usual sound"
                    )
                };
                self.notify(msg, false);
            }
            Cmd::Phones => self.open_phones(),
            Cmd::Translate => {
                self.settings.lyrics_translate = !self.settings.lyrics_translate;
                self.save_settings();
                if self.settings.lyrics_translate {
                    self.open_now(NowTab::Lyrics);
                }
            }
            Cmd::AddFolder => {
                self.open_lib_tab(LibTab::Files);
                self.pick(crate::files::Pick::Folders);
            }
            Cmd::AutoDj => {
                let on = !self.settings.auto_dj;
                self.set_auto_dj(on);
                let msg = if on {
                    t!(
                        "Otomatik DJ açık: sıradaki parça vuruşundan bağlanacak",
                        "Auto DJ is on: the next track will be blended on the beat"
                    )
                } else {
                    t!("Otomatik DJ kapalı", "Auto DJ is off")
                };
                self.notify(msg, false);
            }
            Cmd::Flow => {
                let on = !self.settings.flow_comments;
                self.set_flow(on);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranking() {
        assert!(rank("Ekolayzer", "eq bas", "eko") > rank("Geçmiş ekolu", "", "eko"));
        assert!(rank("Şarkı sözleri", "karaoke", &norm("sözl")).is_some());
        assert!(rank("Şarkı sözleri", "karaoke", "sarki kara").is_some());
        assert_eq!(rank("Ayarlar", "", "xyz"), None);
        assert_eq!(rank("Ayarlar", "", ""), Some(0));
    }
}
