//! Rust, app.rs, egui arayüzü — koyu tema, turuncu vurgu, dalga formu, alt oynatıcı çubuğu

use crate::discord::{Activity, Discord};
use crate::fonts::Fonts;
use crate::i18n::{self, LangPref};
use crate::icons::{self, Icon};
use crate::player::{Player, Status};
use crate::sc::{Entry, EntryKind, LibPage, Library, Me, Res, Sc, Track, PAGE};
use crate::session;
use crate::settings::{self, Settings};
use crate::util::{fmt_count, fmt_time, normalize_token};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke,
    TextureId,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const ORANGE: Color32 = Color32::from_rgb(255, 85, 0);
pub const TEXT: Color32 = Color32::from_rgb(235, 235, 235);
pub const MUTED: Color32 = Color32::from_rgb(150, 150, 150);
const ORANGE_HOVER: Color32 = Color32::from_rgb(150, 62, 18);
const BG: Color32 = Color32::from_rgb(18, 18, 18);
const PANEL: Color32 = Color32::from_rgb(26, 26, 26);
/// ikonların "oyulmuş" kısımları için (oynatıcı çubuğu ve mini oynatıcı zemini)
pub const BAR_BG: Color32 = PANEL;
const HEADER: Color32 = Color32::from_rgb(10, 10, 10);
const ROW_HOVER: Color32 = Color32::from_rgb(36, 36, 36);
const WAVE_IDLE: Color32 = Color32::from_rgb(90, 90, 90);
const WAVE_BUFFER: Color32 = Color32::from_rgb(130, 130, 130);
const ERROR: Color32 = Color32::from_rgb(255, 110, 90);

const ROW_H: f32 = 64.0;
const ROW_ART: f32 = 48.0;
const HERO_H: f32 = 210.0;
const HERO_ART: f32 = 160.0;
/// Bellekte tutulan en fazla kapak dokusu (67px ≈ 18 KB, 300px ≈ 360 KB)
const ART_CACHE_MAX: usize = 160;
const ART_INFLIGHT_MAX: usize = 6;
const ART_STALE_FRAMES: u64 = 30;
const WAVE_BUCKETS: usize = 600;
const NOTICE_TTL: Duration = Duration::from_secs(6);
const QUICK_TAGS: [&str; 6] = ["lofi", "phonk", "deep house", "techno", "türkçe rap", "ambient"];

/// Listenin devamı nereden gelir
#[derive(Clone)]
enum More {
    Search { q: String, offset: u32 },
    Href(String),
    LibHref(Library, String),
}

enum Msg {
    Tracks {
        seq: u64,
        append: bool,
        title: Option<String>,
        res: Res<(Vec<Track>, Option<More>)>,
    },
    Entries {
        seq: u64,
        append: bool,
        title: Option<String>,
        res: Res<(Vec<Entry>, Option<More>)>,
    },
    Me {
        from_disk: bool,
        res: Res<(String, Me)>,
    },
    LikedIds(Res<HashSet<u64>>),
    FollowingIds(Res<HashSet<u64>>),
    Audio {
        gen: u64,
        res: Res<Vec<u8>>,
    },
    Art {
        url: String,
        img: Option<(egui::ColorImage, Color32)>,
    },
    Wave {
        id: u64,
        res: Res<Vec<f32>>,
    },
    Update(Res<(String, String)>),
}

/// Uyku zamanlayıcısı
#[derive(Clone, Copy, PartialEq)]
enum Sleep {
    Off,
    At(Instant),
    EndOfTrack,
}

enum ArtSlot {
    Queued(u64),
    Loading,
    Ready(egui::TextureHandle, u64, Color32),
    Failed,
}

#[derive(Clone, Copy, PartialEq)]
enum Repeat {
    Off,
    All,
    One,
}

impl Repeat {
    fn cycle(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

pub struct App {
    ctx: egui::Context,
    sc: Arc<Sc>,
    player: Player,
    pstat: Status,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,

    query: String,
    results: Vec<Track>,
    results_title: String,
    search_seq: u64,
    searching: bool,
    more: Option<More>,
    /// true: liste playlist/kişi satırları gösteriyor
    showing_entries: bool,
    entries: Vec<Entry>,
    /// playlist/kişiye girince geri dönülecek liste
    back: Option<(String, Vec<Entry>, Option<More>)>,
    nav: Option<Library>,

    me: Option<Me>,
    login_open: bool,
    login_input: String,
    login_busy: bool,
    settings: Settings,
    settings_open: bool,
    fonts: Fonts,
    discord: Discord,
    /// son gönderilen Discord durumunun özeti: (parça, duraklatıldı mı, başlangıç/2 sn)
    discord_key: Option<(u64, bool, i64)>,
    update: Option<(String, String)>,
    sleep: Sleep,
    mini: bool,
    full_size: egui::Vec2,
    liked: HashSet<u64>,
    following: HashSet<u64>,
    /// tarayıcıda beğen/takip için sayfa açıldı; pencereye dönülünce durumları yenile
    refresh_on_focus: bool,
    was_focused: bool,

    queue: Vec<Track>,
    cur: Option<usize>,
    gen: u64,
    loading: bool,
    load_progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    wave: Option<(u64, Vec<f32>)>,

    art: HashMap<String, ArtSlot>,
    art_queue: VecDeque<String>,
    art_inflight: usize,

    shuffle: bool,
    repeat: Repeat,
    volume: f32,
    muted: bool,
    notice: Option<(String, bool, Instant)>,
    rng: u64,
    frame: u64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        apply_style(&ctx);
        let fonts = Fonts::install(&ctx);
        let loaded_settings = settings::load();
        i18n::apply(loaded_settings.lang);
        let (tx, rx) = mpsc::channel();
        let repaint_ctx = ctx.clone();
        let player = Player::new(Arc::new(move || repaint_ctx.request_repaint()));
        let volume = loaded_settings.volume;
        player.set_volume(volume * volume);
        let rng = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9)
            | 1;
        let sc = Arc::new(Sc::new());
        let stored = session::load();
        let login_busy = stored.is_some();
        let mut app = Self {
            ctx,
            sc,
            player,
            pstat: Status::default(),
            tx,
            rx,
            query: String::new(),
            results: Vec::new(),
            results_title: String::new(),
            search_seq: 0,
            searching: false,
            more: None,
            showing_entries: false,
            entries: Vec::new(),
            back: None,
            nav: None,
            me: None,
            login_open: false,
            login_input: String::new(),
            login_busy,
            settings: Settings::default(),
            settings_open: false,
            fonts,
            discord: Discord::new(),
            discord_key: None,
            update: None,
            sleep: Sleep::Off,
            mini: false,
            full_size: vec2(1100.0, 720.0),
            liked: HashSet::new(),
            following: HashSet::new(),
            refresh_on_focus: false,
            was_focused: true,
            queue: Vec::new(),
            cur: None,
            gen: 0,
            loading: false,
            load_progress: Arc::new(AtomicU32::new(0)),
            cancel: Arc::new(AtomicBool::new(false)),
            wave: None,
            art: HashMap::new(),
            art_queue: VecDeque::new(),
            art_inflight: 0,
            shuffle: false,
            repeat: Repeat::Off,
            volume,
            muted: false,
            notice: None,
            rng,
            frame: 0,
        };
        app.settings = loaded_settings;
        let sc = app.sc.clone();
        app.spawn(move || Msg::Update(sc.latest_release()));
        if let Some(token) = stored {
            app.verify_token(token, true);
        }
        app
    }

    // ---------- durum ----------

    fn current(&self) -> Option<&Track> {
        self.cur.and_then(|i| self.queue.get(i))
    }

    fn current_id(&self) -> Option<u64> {
        self.current().map(|t| t.id)
    }

    fn pos_ms(&self) -> u64 {
        if self.loading || self.pstat.gen != self.gen {
            0
        } else {
            self.pstat.pos.as_millis() as u64
        }
    }

    fn is_playing(&self) -> bool {
        !self.loading && self.pstat.gen == self.gen && self.pstat.active && !self.pstat.paused
    }

    fn notify(&mut self, msg: impl Into<String>, is_err: bool) {
        self.notice = Some((msg.into(), is_err, Instant::now()));
    }

    fn spawn(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    // ---------- arama ----------

    fn submit(&mut self) {
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        let seq = self.begin_list(None);
        let sc = self.sc.clone();
        if q.contains("soundcloud.com/") {
            self.spawn(move || match sc.resolve(&q) {
                Ok((title, list)) => Msg::Tracks {
                    seq,
                    append: false,
                    title: Some(title),
                    res: Ok((list, None)),
                },
                Err(e) => Msg::Tracks {
                    seq,
                    append: false,
                    title: None,
                    res: Err(e),
                },
            });
        } else {
            let title = tf!("“{}” için sonuçlar", "Results for “{}”", q);
            self.spawn(move || search_msg(&sc, seq, false, Some(title), q, 0));
        }
    }

    /// Yeni liste isteği: eski yanıtları geçersiz kılar, sekmeyi işaretler.
    fn begin_list(&mut self, nav: Option<Library>) -> u64 {
        self.search_seq += 1;
        self.searching = true;
        self.more = None;
        self.back = None;
        self.nav = nav;
        self.search_seq
    }

    fn load_more(&mut self) {
        if self.searching {
            return;
        }
        let Some(more) = self.more.take() else { return };
        let (seq, sc) = (self.search_seq, self.sc.clone());
        self.searching = true;
        match more {
            More::Search { q, offset } => self.spawn(move || search_msg(&sc, seq, true, None, q, offset)),
            More::Href(href) => self.spawn(move || Msg::Tracks {
                seq,
                append: true,
                title: None,
                res: sc.tracks_next(&href).map(|(t, n)| (t, n.map(More::Href))),
            }),
            More::LibHref(lib, href) => {
                self.spawn(move || lib_msg(seq, true, None, lib, sc.library_next(lib, &href)))
            }
        }
    }

    // ---------- hesap ----------

    fn verify_token(&mut self, token: String, from_disk: bool) {
        self.login_busy = true;
        self.sc.set_token(Some(token.clone()));
        let sc = self.sc.clone();
        self.spawn(move || Msg::Me {
            from_disk,
            res: sc.me().map(|me| (token, me)),
        });
    }

    fn submit_login(&mut self) {
        match normalize_token(&self.login_input) {
            Some(token) => self.verify_token(token, false),
            None => self.notify(
                t!(
                    "Bu bir oturum anahtarına benzemiyor (2- ile başlayan değer)",
                    "That doesn't look like a session token (it starts with 2-)"
                ),
                true,
            ),
        }
    }

    fn logout(&mut self) {
        self.sc.set_token(None);
        session::clear();
        self.me = None;
        self.liked.clear();
        self.following.clear();
        self.refresh_on_focus = false;
        if self.nav.is_some() || self.back.is_some() {
            self.search_seq += 1;
            self.searching = false;
            self.results.clear();
            self.entries.clear();
            self.showing_entries = false;
            self.more = None;
            self.back = None;
            self.nav = None;
        }
        self.notify(t!("Çıkış yapıldı", "Signed out"), false);
    }

    fn open_library(&mut self, lib: Library) {
        let Some(me_id) = self.me.as_ref().map(|m| m.id) else {
            return;
        };
        let seq = self.begin_list(Some(lib));
        let sc = self.sc.clone();
        self.spawn(move || {
            lib_msg(
                seq,
                false,
                Some(lib.title().to_owned()),
                lib,
                sc.library(lib, me_id),
            )
        });
    }

    fn open_entry(&mut self, i: usize) {
        let Some(entry) = self.entries.get(i).cloned() else {
            return;
        };
        let back = (
            self.results_title.clone(),
            self.entries.clone(),
            self.more.clone(),
        );
        let nav = self.nav;
        let seq = self.begin_list(nav);
        self.back = Some(back);
        let sc = self.sc.clone();
        self.spawn(move || Msg::Tracks {
            seq,
            append: false,
            title: Some(entry.title.clone()),
            res: sc.open_entry(entry.kind).map(|(t, n)| (t, n.map(More::Href))),
        });
    }

    fn load_account_data(&self) {
        let Some(me_id) = self.me.as_ref().map(|m| m.id) else {
            return;
        };
        let sc = self.sc.clone();
        self.spawn(move || Msg::LikedIds(sc.liked_ids()));
        let sc = self.sc.clone();
        self.spawn(move || Msg::FollowingIds(sc.following_ids(me_id)));
    }

    /// SoundCloud yazma isteklerini bot korumasıyla kestiği için beğen/takip/playlist
    /// işlemleri ilgili sayfa tarayıcıda açılarak yapılır.
    fn open_on_soundcloud(&mut self, url: Option<String>, action: &str) {
        match url.filter(|u| u.starts_with("https://soundcloud.com/")) {
            Some(u) => {
                self.ctx.open_url(egui::OpenUrl::new_tab(u));
                self.refresh_on_focus = true;
                self.notify(
                    tf!(
                        "{} için SoundCloud tarayıcıda açıldı",
                        "Opened SoundCloud in your browser to {}",
                        action
                    ),
                    false,
                );
            }
            None => self.notify(
                t!(
                    "Bu öğenin SoundCloud bağlantısı yok",
                    "This item has no SoundCloud link"
                ),
                true,
            ),
        }
    }

    /// Satır/başlık sağ tık menüsü; seçilen (url, işlem) döner.
    fn link_menu(
        ui: &mut egui::Ui,
        track_url: &Option<String>,
        artist_url: &Option<String>,
    ) -> Option<(Option<String>, &'static str)> {
        let mut pick = None;
        if ui
            .button(t!(
                "Beğen / playlist'e ekle (SoundCloud'da)",
                "Like / add to playlist (on SoundCloud)"
            ))
            .clicked()
        {
            pick = Some((track_url.clone(), t!("Beğenmek", "like it")));
            ui.close_menu();
        }
        if ui
            .button(t!(
                "Sanatçıyı takip et (SoundCloud'da)",
                "Follow artist (on SoundCloud)"
            ))
            .clicked()
        {
            pick = Some((artist_url.clone(), t!("Takip etmek", "follow")));
            ui.close_menu();
        }
        pick
    }

    // ---------- uyku zamanlayıcısı ----------

    fn sleep_button(&mut self, ui: &mut egui::Ui) {
        let active = self.sleep != Sleep::Off;
        let tip = match self.sleep {
            Sleep::Off => t!("Uyku zamanlayıcısı", "Sleep timer").to_owned(),
            Sleep::EndOfTrack => t!("Parça bitince duracak", "Stops when the track ends").to_owned(),
            Sleep::At(t) => {
                let mins = t.saturating_duration_since(Instant::now()).as_secs().div_ceil(60);
                tf!("{} dk sonra duracak", "Stops in {} min", mins)
            }
        };
        let resp = icons::button(ui, Icon::Moon, 26.0, active).on_hover_text(tip);
        let popup = ui.make_persistent_id("sleep_popup");
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup));
        }
        let mut choice = None;
        egui::popup_above_or_below_widget(
            ui,
            popup,
            &resp,
            egui::AboveOrBelow::Above,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(170.0);
                ui.label(
                    RichText::new(t!("Uyku zamanlayıcısı", "Sleep timer"))
                        .size(12.0)
                        .color(MUTED),
                );
                for mins in [15u64, 30, 45, 60, 90] {
                    if ui.button(tf!("{} dakika", "{} minutes", mins)).clicked() {
                        choice = Some(Sleep::At(Instant::now() + Duration::from_secs(mins * 60)));
                    }
                }
                if ui.button(t!("Parça bitince", "End of track")).clicked() {
                    choice = Some(Sleep::EndOfTrack);
                }
                if ui.button(t!("Kapat", "Off")).clicked() {
                    choice = Some(Sleep::Off);
                }
            },
        );
        if let Some(c) = choice {
            self.sleep = c;
        }
    }

    fn tick_sleep(&mut self) {
        if let Sleep::At(t) = self.sleep {
            if Instant::now() >= t {
                self.sleep = Sleep::Off;
                if self.is_playing() {
                    self.player.toggle();
                }
                self.notify(t!("Uyku zamanlayıcısı: durduruldu", "Sleep timer: paused"), false);
            }
        }
    }

    // ---------- mini oynatıcı ----------

    fn set_mini(&mut self, on: bool) {
        if on == self.mini {
            return;
        }
        let ctx = self.ctx.clone();
        if on {
            if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
                self.full_size = r.size();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(300.0, 96.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(400.0, 96.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(760.0, 480.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.full_size));
        }
        self.mini = on;
    }

    fn mini_view(&mut self, ctx: &egui::Context) {
        let info = self.current().map(|t| {
            (
                t.id,
                t.title().to_owned(),
                t.artist().to_owned(),
                t.art_url("t67x67"),
                t.duration_ms(),
            )
        });
        let tex = info
            .as_ref()
            .and_then(|i| i.3.clone())
            .and_then(|u| self.art_tex(&u));
        egui::CentralPanel::default()
            .frame(Frame::none().fill(PANEL).inner_margin(Margin::same(10.0)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                    draw_art(ui.painter(), r, tex, info.as_ref().map_or(0, |i| i.0));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        let text_w = (ui.available_width() - 150.0).max(60.0);
                        ui.set_max_width(text_w);
                        ui.add_space(6.0);
                        let (title, artist) = info
                            .as_ref()
                            .map(|i| (i.1.clone(), i.2.clone()))
                            .unwrap_or_else(|| {
                                (
                                    t!("Çalan bir şey yok", "Nothing playing").to_owned(),
                                    String::new(),
                                )
                            });
                        ui.add(egui::Label::new(RichText::new(artist).size(11.0).color(MUTED)).truncate());
                        ui.add(egui::Label::new(RichText::new(title).size(13.0).color(TEXT)).truncate());
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::button(ui, Icon::Expand, 26.0, false)
                            .on_hover_text(t!("Tam pencere", "Full window"))
                            .clicked()
                        {
                            self.set_mini(false);
                        }
                        if icons::button(ui, Icon::Next, 28.0, false).clicked() {
                            self.next(false);
                        }
                        let play_icon = if self.is_playing() {
                            Icon::Pause
                        } else {
                            Icon::Play
                        };
                        if icons::button(ui, play_icon, 32.0, false).clicked() {
                            self.toggle();
                        }
                        if icons::button(ui, Icon::Prev, 28.0, false).clicked() {
                            self.prev();
                        }
                    });
                });
                // en altta ince ilerleme çizgisi
                let dur = info.as_ref().map_or(0, |i| i.4);
                let f = if dur > 0 {
                    (self.pos_ms() as f32 / dur as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let y = full.bottom() + 8.0;
                let bar = Rect::from_min_max(pos2(full.left() - 10.0, y), pos2(full.right() + 10.0, y + 2.0));
                ui.painter().rect_filled(bar, 0.0, Color32::from_gray(60));
                let done = Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * f, bar.bottom()));
                ui.painter().rect_filled(done, 0.0, ORANGE);
            });
    }

    // ---------- ayarlar ----------

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = true;
        let mut changed = false;
        let mut check_update = false;
        egui::Window::new(t!("Ayarlar", "Settings"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(360.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(RichText::new(t!("Dil", "Language")).strong().color(TEXT));
                for (pref, label) in [
                    (LangPref::System, t!("Sistem dili", "System language")),
                    (LangPref::Turkish, "Türkçe"),
                    (LangPref::English, "English"),
                ] {
                    if ui.radio_value(&mut self.settings.lang, pref, label).changed() {
                        i18n::apply(pref);
                        changed = true;
                    }
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Discord").strong().color(TEXT));
                if Discord::available() {
                    if ui
                        .checkbox(
                            &mut self.settings.discord,
                            t!(
                                "Dinlediğimi Discord'da göster",
                                "Show what I'm listening to on Discord"
                            ),
                        )
                        .changed()
                    {
                        changed = true;
                        if !self.settings.discord {
                            self.discord.set(None);
                            self.discord_key = None;
                        }
                    }
                } else {
                    ui.label(
                        RichText::new(t!(
                            "Bu sürümde Discord durumu yapılandırılmamış.",
                            "Discord status isn't configured in this build."
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                }
                ui.add_space(10.0);
                ui.label(RichText::new(t!("Sürüm", "Version")).strong().color(TEXT));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("RustCloud {}", env!("APP_VERSION"))).color(MUTED));
                    if ui
                        .button(t!("Güncellemeleri denetle", "Check for updates"))
                        .clicked()
                    {
                        check_update = true;
                    }
                });
                if let Some((tag, _)) = &self.update {
                    ui.label(RichText::new(tf!("{} sürümü mevcut", "{} is available", tag)).color(ORANGE));
                }
            });
        if changed {
            settings::save(&self.settings);
        }
        if check_update {
            let sc = self.sc.clone();
            self.spawn(move || Msg::Update(sc.latest_release()));
            self.notify(t!("Güncellemeler denetleniyor…", "Checking for updates…"), false);
        }
        if !open {
            self.settings_open = false;
        }
    }

    // ---------- Discord ----------

    fn sync_discord(&mut self) {
        if !Discord::available() {
            return;
        }
        let want = if self.settings.discord {
            self.current().cloned()
        } else {
            None
        };
        let Some(track) = want else {
            if self.discord_key.take().is_some() {
                self.discord.set(None);
            }
            return;
        };
        if self.loading {
            return; // yüklenirken eski durumu koru
        }
        let paused = !self.is_playing();
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let start = now_ms - self.pos_ms() as i64;
        let key = (track.id, paused, if paused { 0 } else { start / 2000 });
        if self.discord_key == Some(key) {
            return;
        }
        self.discord_key = Some(key);
        let dur = track.duration_ms() as i64;
        self.discord.set(Some(Activity {
            title: track.title().to_owned(),
            artist: track.artist().to_owned(),
            url: track.permalink_url.clone(),
            art: track.art_url("t500x500"),
            start_ms: (!paused).then_some(start),
            end_ms: (!paused && dur > 0).then_some(start + dur),
            paused_label: paused.then(|| t!("Duraklatıldı", "Paused").to_owned()),
            button_label: t!("SoundCloud'da dinle", "Listen on SoundCloud").to_owned(),
        }));
    }

    fn go_back(&mut self) {
        let Some((title, entries, more)) = self.back.take() else {
            return;
        };
        self.search_seq += 1;
        self.searching = false;
        self.results_title = title;
        self.entries = entries;
        self.more = more;
        self.showing_entries = true;
    }

    // ---------- çalma ----------

    fn start(&mut self, i: usize) {
        let Some(track) = self.queue.get(i).cloned() else {
            return;
        };
        self.cur = Some(i);
        self.gen += 1;
        let gen = self.gen;
        self.cancel.store(true, Relaxed); // önceki indirmeyi durdur
        self.cancel = Arc::new(AtomicBool::new(false));
        self.load_progress = Arc::new(AtomicU32::new(0));
        self.loading = true;
        self.wave = None;
        self.player.stop();

        let (sc, cancel, progress) = (self.sc.clone(), self.cancel.clone(), self.load_progress.clone());
        let t = track.clone();
        self.spawn(move || Msg::Audio {
            gen,
            res: sc.fetch_audio(&t, &progress, &cancel),
        });

        if let Some(url) = track.waveform_json_url() {
            let (sc, id) = (self.sc.clone(), track.id);
            self.spawn(move || Msg::Wave {
                id,
                res: sc.waveform(&url, WAVE_BUCKETS),
            });
        }
    }

    fn row_clicked(&mut self, i: usize) {
        let id = self.results[i].id;
        if !self.results[i].is_playable() {
            let msg = if self.results[i].is_drm_only() {
                t!(
                    "Bu parça DRM korumalı, çalınamıyor",
                    "This track is DRM-protected and can't be played"
                )
            } else {
                t!(
                    "Bu parçanın çalınabilir bir formatı yok",
                    "This track has no playable format"
                )
            };
            self.notify(msg, true);
            return;
        }
        if self.current_id() == Some(id) && !self.loading {
            self.toggle();
        } else {
            self.queue = self.results.clone();
            self.start(i);
        }
    }

    fn toggle(&mut self) {
        if self.loading {
            return;
        }
        if self.pstat.gen == self.gen && self.pstat.active {
            self.player.toggle();
        } else if let Some(c) = self.cur {
            self.start(c); // bitmiş ya da hata almış parçayı baştan
        } else if let Some(first) = self.results.iter().position(Track::is_playable) {
            self.queue = self.results.clone();
            self.start(first);
        }
    }

    fn next(&mut self, auto: bool) {
        let Some(c) = self.cur else { return };
        let n = self.queue.len();
        if n == 0 {
            return;
        }
        if auto && self.repeat == Repeat::One {
            self.start(c);
            return;
        }
        // DRM'li / çalınamayan parçalar atlanır
        let playable: Vec<usize> = (0..n)
            .filter(|&i| i != c && self.queue[i].is_playable())
            .collect();
        if playable.is_empty() {
            return;
        }
        let i = if self.shuffle {
            playable[(self.next_rand() % playable.len() as u64) as usize]
        } else if let Some(&i) = playable.iter().find(|&&i| i > c) {
            i
        } else if self.repeat == Repeat::All {
            playable[0]
        } else {
            return;
        };
        self.start(i);
    }

    fn prev(&mut self) {
        let Some(c) = self.cur else { return };
        let earlier = (0..c).rev().find(|&i| self.queue[i].is_playable());
        match earlier {
            Some(i) if self.pos_ms() <= 3_000 => self.start(i),
            _ => self.seek_frac(0.0),
        }
    }

    fn seek_frac(&mut self, f: f32) {
        if self.loading || self.pstat.gen != self.gen {
            return;
        }
        let Some(dur) = self.current().map(Track::duration_ms) else {
            return;
        };
        let ms = (f.clamp(0.0, 1.0) as f64 * dur as f64) as u64;
        self.player.seek(Duration::from_millis(ms));
    }

    fn apply_volume(&self) {
        let v = if self.muted {
            0.0
        } else {
            self.volume * self.volume
        };
        self.player.set_volume(v);
    }

    // ---------- arka plan mesajları ----------

    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Tracks {
                    seq,
                    append,
                    title,
                    res,
                } => {
                    if seq != self.search_seq {
                        continue;
                    }
                    self.searching = false;
                    match res {
                        Ok((list, more)) => {
                            self.more = more;
                            self.showing_entries = false;
                            if append {
                                self.results.extend(list);
                            } else {
                                self.results = list;
                                if self.results.is_empty() {
                                    self.notify(t!("Burada parça yok", "No tracks here"), false);
                                }
                            }
                            if let Some(t) = title {
                                self.results_title = t;
                            }
                        }
                        Err(e) => self.list_error(e),
                    }
                }
                Msg::Entries {
                    seq,
                    append,
                    title,
                    res,
                } => {
                    if seq != self.search_seq {
                        continue;
                    }
                    self.searching = false;
                    match res {
                        Ok((list, more)) => {
                            self.more = more;
                            self.showing_entries = true;
                            if append {
                                self.entries.extend(list);
                            } else {
                                self.entries = list;
                                if self.entries.is_empty() {
                                    self.notify(t!("Burada bir şey yok", "Nothing here"), false);
                                }
                            }
                            if let Some(t) = title {
                                self.results_title = t;
                            }
                        }
                        Err(e) => self.list_error(e),
                    }
                }
                Msg::Me { from_disk, res } => {
                    self.login_busy = false;
                    match res {
                        Ok((token, me)) => {
                            if !from_disk {
                                if let Err(e) = session::save(&token) {
                                    self.notify(
                                        tf!(
                                            "Giriş yapıldı ama kaydedilemedi: {}",
                                            "Signed in, but the session couldn't be saved: {}",
                                            e
                                        ),
                                        true,
                                    );
                                }
                            }
                            self.login_open = false;
                            self.login_input.clear();
                            if !from_disk {
                                self.notify(tf!("Hoş geldin, {}", "Welcome, {}", me.username), false);
                            }
                            self.me = Some(me);
                            self.load_account_data();
                            if !from_disk {
                                self.open_library(Library::Likes);
                            }
                        }
                        Err(e) => {
                            self.sc.set_token(None);
                            let rejected = e.contains("HTTP 401") || e.contains("HTTP 403");
                            if from_disk && rejected {
                                session::clear();
                                self.notify(
                                    t!(
                                        "Oturumun süresi dolmuş, tekrar giriş yap",
                                        "Your session has expired, please sign in again"
                                    ),
                                    true,
                                );
                            } else if rejected {
                                self.notify(
                                    t!(
                                        "Anahtar kabul edilmedi, doğru değeri kopyaladığından emin ol",
                                        "The token was rejected; make sure you copied the right value"
                                    ),
                                    true,
                                );
                            } else {
                                self.notify(
                                    tf!("Hesap doğrulanamadı: {}", "Couldn't verify the account: {}", e),
                                    true,
                                );
                            }
                        }
                    }
                }
                Msg::LikedIds(res) => match res {
                    Ok(ids) => self.liked = ids,
                    Err(e) => self.notify(tf!("Beğeniler okunamadı: {}", "Couldn't load likes: {}", e), true),
                },
                Msg::Update(res) => {
                    if let Ok((tag, url)) = res {
                        if crate::util::version_newer(&tag, env!("APP_VERSION")) {
                            self.update = Some((tag, url));
                        }
                    }
                }
                Msg::FollowingIds(res) => match res {
                    Ok(ids) => self.following = ids,
                    Err(e) => self.notify(
                        tf!("Takip listesi okunamadı: {}", "Couldn't load followings: {}", e),
                        true,
                    ),
                },
                Msg::Audio { gen, res } => {
                    if gen != self.gen {
                        continue;
                    }
                    self.loading = false;
                    match res {
                        Ok(bytes) => self.player.load(gen, bytes),
                        Err(e) => self.notify(tf!("Çalınamadı: {}", "Can't play: {}", e), true),
                    }
                }
                Msg::Art { url, img } => {
                    self.art_inflight = self.art_inflight.saturating_sub(1);
                    let slot = match img {
                        Some((image, tint)) => {
                            let tex = self
                                .ctx
                                .load_texture(url.clone(), image, egui::TextureOptions::LINEAR);
                            ArtSlot::Ready(tex, self.frame, tint)
                        }
                        None => ArtSlot::Failed,
                    };
                    self.art.insert(url, slot);
                    self.evict_art();
                }
                Msg::Wave { id, res } => {
                    if self.current_id() == Some(id) {
                        self.wave = res.ok().map(|w| (id, w));
                    }
                }
            }
        }
    }

    fn poll_player(&mut self) {
        // yeni gelen başlıklarda Çince/Japonca/Korece varsa fontlarını bir kez yükle
        let ctx = self.ctx.clone();
        self.fonts.check(
            &ctx,
            self.results
                .iter()
                .flat_map(|t| [t.title(), t.artist()])
                .chain(
                    self.entries
                        .iter()
                        .flat_map(|e| [e.title.as_str(), e.subtitle.as_str()]),
                )
                .chain(self.queue.iter().flat_map(|t| [t.title(), t.artist()])),
        );
        self.pstat = self.player.status();
        if let Some(e) = self.player.take_error() {
            self.notify(e, true);
        }
        if let Some(g) = self.player.take_ended() {
            if g == self.gen && !self.loading {
                if self.sleep == Sleep::EndOfTrack {
                    self.sleep = Sleep::Off;
                    self.notify(
                        t!(
                            "Uyku zamanlayıcısı: parça bitti, durduruldu",
                            "Sleep timer: track ended, stopped"
                        ),
                        false,
                    );
                } else {
                    self.next(true);
                }
            }
        }
    }

    // ---------- kapak önbelleği ----------

    fn art_tex(&mut self, url: &str) -> Option<TextureId> {
        let frame = self.frame;
        if !self.art.contains_key(url) {
            self.art.insert(url.to_owned(), ArtSlot::Queued(frame));
            self.art_queue.push_back(url.to_owned());
            return None;
        }
        match self.art.get_mut(url) {
            Some(ArtSlot::Ready(tex, used, _)) => {
                *used = frame;
                Some(tex.id())
            }
            Some(ArtSlot::Queued(seen)) => {
                *seen = frame;
                None
            }
            _ => None,
        }
    }

    fn art_tint(&self, url: &str) -> Option<Color32> {
        match self.art.get(url) {
            Some(ArtSlot::Ready(_, _, tint)) => Some(*tint),
            _ => None,
        }
    }

    fn pump_art(&mut self) {
        while self.art_inflight < ART_INFLIGHT_MAX {
            let Some(url) = self.art_queue.pop_front() else {
                break;
            };
            let fresh = match self.art.get(&url) {
                Some(ArtSlot::Queued(seen)) => Some(self.frame.saturating_sub(*seen) <= ART_STALE_FRAMES),
                _ => None,
            };
            match fresh {
                Some(true) => {}
                Some(false) => {
                    // ekrandan çıktı; tekrar görünürse yeniden istenir
                    self.art.remove(&url);
                    continue;
                }
                None => continue,
            }
            self.art.insert(url.clone(), ArtSlot::Loading);
            self.art_inflight += 1;
            let sc = self.sc.clone();
            self.spawn(move || {
                let img = sc.get_bytes(&url).ok().and_then(|b| decode_art(&b));
                Msg::Art { url, img }
            });
        }
    }

    fn evict_art(&mut self) {
        let mut ready: Vec<(u64, String)> = self
            .art
            .iter()
            .filter_map(|(k, s)| match s {
                ArtSlot::Ready(_, used, _) => Some((*used, k.clone())),
                _ => None,
            })
            .collect();
        if ready.len() <= ART_CACHE_MAX {
            return;
        }
        ready.sort_unstable_by_key(|(used, _)| *used);
        let excess = ready.len() - ART_CACHE_MAX;
        for (_, key) in ready.into_iter().take(excess) {
            self.art.remove(&key); // TextureHandle drop → GPU dokusu serbest
        }
    }

    // ---------- klavye ----------

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (space, left, right) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
            )
        });
        if space {
            self.toggle();
        }
        if left || right {
            let dur = self.current().map(Track::duration_ms).unwrap_or(0);
            if dur > 0 {
                let target = self.pos_ms() as i64 + if right { 10_000 } else { -10_000 };
                self.seek_frac(target.max(0) as f32 / dur as f32);
            }
        }
    }

    // ---------- arayüz ----------

    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .exact_height(56.0)
            .frame(
                Frame::none()
                    .fill(HEADER)
                    .inner_margin(Margin::symmetric(16.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    icons::logo(ui);
                    ui.add_space(20.0);
                    let width = (ui.available_width() - 260.0).clamp(160.0, 460.0);
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .hint_text(t!(
                                "Ara ya da SoundCloud linki yapıştır…",
                                "Search or paste a SoundCloud link…"
                            ))
                            .desired_width(width),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let go = ui.add(
                        egui::Button::new(RichText::new(t!("Ara", "Search")).color(Color32::WHITE).strong())
                            .fill(ORANGE)
                            .rounding(4.0),
                    );
                    if enter || go.clicked() {
                        self.submit();
                        if enter {
                            edit.request_focus();
                        }
                    }
                    if self.searching {
                        ui.spinner();
                    }
                    let notice = self.notice.as_ref().map(|(m, e, _)| (m.clone(), *e));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t!("Ayarlar", "Settings")).clicked() {
                            self.settings_open = !self.settings_open;
                        }
                        if let Some((tag, url)) = self.update.clone() {
                            let btn = egui::Button::new(
                                RichText::new(tf!("Yeni sürüm: {}", "New version: {}", tag))
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(ORANGE)
                            .rounding(4.0);
                            if ui
                                .add(btn)
                                .on_hover_text(t!("İndirme sayfasını açar", "Opens the download page"))
                                .clicked()
                            {
                                self.ctx.open_url(egui::OpenUrl::new_tab(url));
                            }
                        }
                        if let Some((msg, is_err)) = notice {
                            let color = if is_err { ERROR } else { MUTED };
                            ui.add(egui::Label::new(RichText::new(msg).color(color)).truncate());
                        }
                    });
                });
            });
    }

    fn player_bar(&mut self, ctx: &egui::Context) {
        let info = self.current().map(|t| {
            (
                t.id,
                t.title().to_owned(),
                t.artist().to_owned(),
                t.art_url("t67x67"),
                t.duration_ms(),
            )
        });
        let tex = info
            .as_ref()
            .and_then(|i| i.3.clone())
            .and_then(|u| self.art_tex(&u));

        egui::TopBottomPanel::bottom("player")
            .exact_height(64.0)
            .frame(
                Frame::none()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(16.0, 0.0))
                    .stroke(Stroke::new(1.0, Color32::from_gray(40))),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if icons::button(ui, Icon::Prev, 30.0, false)
                        .on_hover_text(t!("Önceki", "Previous"))
                        .clicked()
                    {
                        self.prev();
                    }
                    let play_icon = if self.is_playing() {
                        Icon::Pause
                    } else {
                        Icon::Play
                    };
                    if icons::button(ui, play_icon, 34.0, false).clicked() {
                        self.toggle();
                    }
                    if icons::button(ui, Icon::Next, 30.0, false)
                        .on_hover_text(t!("Sonraki", "Next"))
                        .clicked()
                    {
                        self.next(false);
                    }
                    if icons::button(ui, Icon::Shuffle, 28.0, self.shuffle)
                        .on_hover_text(t!("Karıştır", "Shuffle"))
                        .clicked()
                    {
                        self.shuffle = !self.shuffle;
                    }
                    let rep = if self.repeat == Repeat::One {
                        Icon::RepeatOne
                    } else {
                        Icon::Repeat
                    };
                    if icons::button(ui, rep, 28.0, self.repeat != Repeat::Off)
                        .on_hover_text(t!("Tekrar", "Repeat"))
                        .clicked()
                    {
                        self.repeat = self.repeat.cycle();
                    }
                    ui.add_space(10.0);

                    let dur = info.as_ref().map(|i| i.4).unwrap_or(0);
                    let pos = self.pos_ms();
                    ui.label(RichText::new(fmt_time(pos)).monospace().size(12.0).color(ORANGE));
                    let info_w = 230.0;
                    let vol_w = 26.0 + 90.0 + 24.0 + 2.0 * 34.0;
                    let bar_w = (ui.available_width() - 50.0 - vol_w - info_w - 24.0).max(60.0);
                    self.progress_bar(ui, bar_w, pos, dur);
                    ui.label(RichText::new(fmt_time(dur)).monospace().size(12.0).color(MUTED));
                    ui.add_space(8.0);

                    let vol_icon = if self.muted || self.volume == 0.0 {
                        Icon::Mute
                    } else {
                        Icon::Volume
                    };
                    if icons::button(ui, vol_icon, 26.0, false).clicked() {
                        self.muted = !self.muted;
                        self.apply_volume();
                    }
                    let slider = egui::Slider::new(&mut self.volume, 0.0..=1.0)
                        .show_value(false)
                        .trailing_fill(true);
                    let vol = ui.add_sized([90.0, 18.0], slider);
                    if vol.changed() {
                        self.muted = false;
                        self.apply_volume();
                    }
                    if vol.drag_stopped() || (vol.changed() && !vol.dragged()) {
                        self.settings.volume = self.volume;
                        settings::save(&self.settings);
                    }
                    self.sleep_button(ui);
                    if icons::button(ui, Icon::Mini, 26.0, false)
                        .on_hover_text(t!("Mini oynatıcı", "Mini player"))
                        .clicked()
                    {
                        self.set_mini(true);
                    }
                    ui.add_space(8.0);

                    if let Some((id, title, artist, _, _)) = &info {
                        let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        draw_art(ui.painter(), r, tex, *id);
                        ui.vertical(|ui| {
                            ui.set_max_width(info_w - 50.0);
                            ui.add_space(12.0);
                            ui.add(
                                egui::Label::new(RichText::new(artist).size(11.0).color(MUTED)).truncate(),
                            );
                            ui.add(egui::Label::new(RichText::new(title).size(13.0).color(TEXT)).truncate());
                        });
                    }
                });
            });
    }

    fn progress_bar(&mut self, ui: &mut egui::Ui, width: f32, pos: u64, dur: u64) {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 22.0), Sense::click_and_drag());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter().clone();
        let cy = rect.center().y;
        let line = |a: f32, b: f32| {
            Rect::from_min_max(
                pos2(rect.left() + a * rect.width(), cy - 1.5),
                pos2(rect.left() + b * rect.width(), cy + 1.5),
            )
        };
        p.rect_filled(line(0.0, 1.0), 1.5, Color32::from_gray(64));
        if self.loading {
            let lf = self.load_progress.load(Relaxed) as f32 / 1000.0;
            p.rect_filled(line(0.0, lf), 1.5, WAVE_BUFFER);
        }
        let mut f = if dur > 0 {
            (pos as f32 / dur as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pointer_f = resp
            .interact_pointer_pos()
            .or(resp.hover_pos())
            .map(|pp| ((pp.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        if let Some(pf) = pointer_f {
            if resp.dragged() {
                f = pf;
            }
            if resp.drag_stopped() || resp.clicked() {
                self.seek_frac(pf);
                f = pf;
            }
        }
        p.rect_filled(line(0.0, f), 1.5, ORANGE);
        if resp.hovered() || resp.dragged() {
            p.circle_filled(pos2(rect.left() + f * rect.width(), cy), 5.0, ORANGE);
        }
    }

    fn hero(&mut self, ctx: &egui::Context) {
        let Some((id, title, artist, art_url, dur, preview, genre, track_url, artist_url, artist_id)) =
            self.current().map(|t| {
                (
                    t.id,
                    t.title().to_owned(),
                    t.artist().to_owned(),
                    t.art_url("t300x300"),
                    t.duration_ms(),
                    t.is_preview(),
                    t.genre.clone().filter(|g| !g.trim().is_empty()),
                    t.permalink_url.clone(),
                    t.artist_url(),
                    t.artist_id(),
                )
            })
        else {
            return;
        };
        let tex = art_url.as_deref().and_then(|u| self.art_tex(u));
        let tint = art_url
            .as_deref()
            .and_then(|u| self.art_tint(u))
            .unwrap_or(Color32::from_gray(70));

        egui::TopBottomPanel::top("hero")
            .exact_height(HERO_H)
            .frame(Frame::none().inner_margin(Margin::same(20.0)))
            .show(ctx, |ui| {
                paint_gradient(
                    ui.painter(),
                    ui.max_rect().expand(20.0),
                    darken(tint, 0.6),
                    darken(tint, 0.18),
                );
                ui.horizontal_top(|ui| {
                    let left_w = (ui.available_width() - HERO_ART - 24.0).max(200.0);
                    ui.allocate_ui_with_layout(vec2(left_w, HERO_ART), Layout::top_down(Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            if icons::big_play(ui, self.is_playing()).clicked() {
                                self.toggle();
                            }
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                let boxed = Color32::from_black_alpha(220);
                                ui.label(
                                    RichText::new(format!(" {artist} "))
                                        .size(15.0)
                                        .color(Color32::from_gray(210))
                                        .background_color(boxed),
                                );
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(" {title} "))
                                            .size(22.0)
                                            .color(Color32::WHITE)
                                            .background_color(boxed),
                                    )
                                    .truncate(),
                                );
                                ui.horizontal(|ui| {
                                    if let Some(g) = &genre {
                                        tag(ui, &format!("# {g}"), Color32::from_gray(200));
                                    }
                                    if preview {
                                        tag(ui, t!("önizleme · Go+ parçası", "preview · Go+ track"), ORANGE);
                                    }
                                    if self.me.is_some() {
                                        let liked = self.liked.contains(&id);
                                        let heart = icons::button(ui, Icon::Heart, 24.0, liked)
                                            .on_hover_text(if liked {
                                                t!("Beğendin · kaldırmak için SoundCloud'da aç", "Liked · open on SoundCloud to unlike")
                                            } else {
                                                t!("SoundCloud'da beğen", "Like on SoundCloud")
                                            });
                                        if heart.clicked() {
                                            self.open_on_soundcloud(track_url.clone(), t!("Beğenmek", "like it"));
                                        }
                                        let follows = artist_id.is_some_and(|a| self.following.contains(&a));
                                        let label = if follows { t!("Takiptesin", "Following") } else { t!("+ Takip et", "+ Follow") };
                                        let color = if follows { ORANGE } else { TEXT };
                                        if ui
                                            .add(egui::Button::new(
                                                RichText::new(label).size(12.0).color(color),
                                            ))
                                            .on_hover_text(t!("Sanatçının SoundCloud profilini açar", "Opens the artist's SoundCloud profile"))
                                            .clicked()
                                        {
                                            self.open_on_soundcloud(artist_url.clone(), t!("Takip etmek", "follow"));
                                        }
                                        if ui
                                            .add(egui::Button::new(RichText::new(t!("+ Playlist", "+ Playlist")).size(12.0)))
                                            .on_hover_text(
                                                t!(
                                                "Parçayı SoundCloud'da açar; oradan playlist'e eklersin",
                                                "Opens the track on SoundCloud so you can add it to a playlist"
                                            ),
                                            )
                                            .clicked()
                                        {
                                            self.open_on_soundcloud(track_url.clone(), t!("Playlist'e eklemek", "add it to a playlist"));
                                        }
                                    }
                                });
                            });
                        });
                        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                            self.waveform(ui, 70.0, id, dur);
                        });
                    });
                    ui.add_space(24.0);
                    let (r, _) = ui.allocate_exact_size(vec2(HERO_ART, HERO_ART), Sense::hover());
                    draw_art(ui.painter(), r, tex, id);
                });
            });
    }

    /// SoundCloud tarzı çubuk dalga formu: üstte çubuklar, altta soluk yansıma; tıkla → sar.
    fn waveform(&mut self, ui: &mut egui::Ui, height: f32, id: u64, dur: u64) {
        let width = ui.available_width().max(50.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter_at(rect);
        let pos = self.pos_ms();
        let play_f = if dur > 0 { pos as f32 / dur as f32 } else { 0.0 };
        let load_f = if self.loading {
            self.load_progress.load(Relaxed) as f32 / 1000.0
        } else {
            0.0
        };
        let hover_f = resp
            .hover_pos()
            .map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        let samples = self
            .wave
            .as_ref()
            .filter(|(w, _)| *w == id)
            .map(|(_, s)| s.as_slice());

        let (bar, gap) = (2.0, 1.0);
        let n = ((width + gap) / (bar + gap)).floor().max(1.0) as usize;
        let base = rect.top() + height * 0.68;
        for i in 0..n {
            let x = rect.left() + i as f32 * (bar + gap);
            let f = (i as f32 + 0.5) / n as f32;
            let amp = match samples {
                Some(s) if !s.is_empty() => {
                    let a = i * s.len() / n;
                    let b = ((i + 1) * s.len() / n).clamp(a + 1, s.len());
                    s[a..b].iter().copied().fold(0.0, f32::max)
                }
                _ => 0.15,
            }
            .max(0.05);
            let color = if f <= play_f {
                ORANGE
            } else if hover_f.is_some_and(|h| f <= h) {
                ORANGE_HOVER
            } else if f <= load_f {
                WAVE_BUFFER
            } else {
                WAVE_IDLE
            };
            let up = amp * height * 0.68;
            let down = amp * height * 0.32;
            painter.rect_filled(
                Rect::from_min_max(pos2(x, base - up), pos2(x + bar, base - 1.0)),
                0.0,
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(pos2(x, base + 1.0), pos2(x + bar, base + down)),
                0.0,
                color.gamma_multiply(0.45),
            );
        }

        let font = FontId::proportional(11.0);
        for (text, left) in [(fmt_time(pos), true), (fmt_time(dur), false)] {
            let g = painter.layout_no_wrap(text, font.clone(), if left { ORANGE } else { TEXT });
            let size = g.size() + vec2(6.0, 2.0);
            let x = if left { rect.left() } else { rect.right() - size.x };
            let r = Rect::from_min_size(pos2(x, base - size.y - 3.0), size);
            painter.rect_filled(r, 2.0, Color32::from_black_alpha(200));
            painter.galley(r.min + vec2(3.0, 1.0), g, TEXT);
        }

        if resp.clicked() {
            if let Some(h) = hover_f {
                self.seek_frac(h);
            }
        }
    }

    fn list(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG).inner_margin(Margin::symmetric(20.0, 12.0)))
            .show(ctx, |ui| {
                if self.back.is_some() {
                    let label = format!("← {}", self.back.as_ref().map(|b| b.0.as_str()).unwrap_or(""));
                    if ui
                        .add(egui::Label::new(RichText::new(label).color(MUTED)).sense(Sense::click()))
                        .clicked()
                    {
                        self.go_back();
                    }
                    ui.add_space(4.0);
                }
                if self.showing_entries {
                    self.entry_list(ui);
                    return;
                }
                if self.results.is_empty() {
                    self.empty_state(ui);
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&self.results_title).size(16.0).strong().color(TEXT));
                    ui.label(
                        RichText::new(tf!(
                            "{} parça · {} çalınabilir",
                            "{} tracks · {} playable",
                            self.results.len(),
                            self.results.iter().filter(|t| t.is_playable()).count()
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                });
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                let total = self.results.len();
                let mut clicked = None;
                let mut near_end = false;
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show_rows(ui, ROW_H, total, |ui, range| {
                        near_end = range.end + 6 >= total;
                        for i in range {
                            if self.row(ui, i) {
                                clicked = Some(i);
                            }
                        }
                    });
                if let Some(i) = clicked {
                    self.row_clicked(i);
                }
                if near_end {
                    self.load_more();
                }
            });
    }

    fn entry_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.results_title).size(16.0).strong().color(TEXT));
            ui.label(
                RichText::new(tf!("{} öğe", "{} items", self.entries.len()))
                    .size(12.0)
                    .color(MUTED),
            );
            if self.searching {
                ui.spinner();
            }
        });
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let total = self.entries.len();
        let mut clicked = None;
        let mut near_end = false;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show_rows(ui, ROW_H, total, |ui, range| {
                near_end = range.end + 6 >= total;
                for i in range {
                    if self.entry_row(ui, i) {
                        clicked = Some(i);
                    }
                }
            });
        if let Some(i) = clicked {
            self.open_entry(i);
        }
        if near_end {
            self.load_more();
        }
    }

    fn entry_row(&mut self, ui: &mut egui::Ui, i: usize) -> bool {
        let (kind, title, subtitle, art_url, url) = {
            let e = &self.entries[i];
            (
                e.kind,
                e.title.clone(),
                e.subtitle.clone(),
                e.art_url.clone(),
                e.url.clone(),
            )
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let tex = art_url.as_deref().and_then(|u| self.art_tex(u));
        let p = ui.painter().clone();
        if resp.hovered() {
            p.rect_filled(rect.shrink2(vec2(0.0, 2.0)), 4.0, ROW_HOVER);
        }
        let cy = rect.center().y;
        let x = rect.left() + 12.0;
        let seed = match kind {
            EntryKind::Playlist(id) | EntryKind::User(id) => id,
        };
        draw_art(
            &p,
            Rect::from_min_size(pos2(x, cy - ROW_ART / 2.0), vec2(ROW_ART, ROW_ART)),
            tex,
            seed,
        );
        let tx = x + ROW_ART + 14.0;
        let mut right_edge = rect.right() - 20.0;
        let mut follow_hit = false;
        if let (EntryKind::User(uid), true) = (kind, self.me.is_some()) {
            let follows = self.following.contains(&uid);
            let label = if follows {
                t!("Takiptesin", "Following")
            } else {
                t!("+ Takip et", "+ Follow")
            };
            let g = p.layout_no_wrap(
                label.to_owned(),
                FontId::proportional(12.0),
                if follows { ORANGE } else { TEXT },
            );
            let btn = Rect::from_center_size(
                pos2(rect.right() - 20.0 - (g.size().x + 20.0) / 2.0, cy),
                vec2(g.size().x + 20.0, 26.0),
            );
            let r = ui
                .interact(btn, ui.id().with(("follow", uid)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!(
                    "Profili SoundCloud'da açar",
                    "Opens the profile on SoundCloud"
                ));
            let fill = if r.hovered() {
                Color32::from_gray(60)
            } else {
                Color32::from_gray(42)
            };
            p.rect_filled(btn, 13.0, fill);
            p.galley(btn.center() - g.size() / 2.0, g, TEXT);
            follow_hit = r.hovered() || r.clicked();
            if r.clicked() {
                self.open_on_soundcloud(url.clone(), t!("Takip etmek", "follow"));
            }
            right_edge = btn.left() - 12.0;
        }
        let w = (right_edge - tx).max(40.0);
        p.galley(pos2(tx, cy - 17.0), one_line(ui, &title, 14.0, TEXT, w), TEXT);
        p.galley(pos2(tx, cy + 3.0), one_line(ui, &subtitle, 12.0, MUTED, w), MUTED);
        let mut open = false;
        resp.context_menu(|ui| {
            if ui.button(t!("SoundCloud'da aç", "Open on SoundCloud")).clicked() {
                open = true;
                ui.close_menu();
            }
        });
        if open {
            self.open_on_soundcloud(url, t!("Sayfayı görmek", "view the page"));
        }
        resp.clicked() && !follow_hit
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let avatar = self
            .me
            .as_ref()
            .and_then(|m| m.avatar_url.clone())
            .map(|u| u.replacen("-large.", "-t67x67.", 1));
        let avatar_tex = avatar.as_deref().and_then(|u| self.art_tex(u));
        egui::SidePanel::left("library")
            .exact_width(210.0)
            .resizable(false)
            .frame(Frame::none().fill(PANEL).inner_margin(Margin::same(14.0)))
            .show(ctx, |ui| {
                let Some(me) = self.me.clone() else {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t!("Kitaplık", "Library"))
                            .size(16.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(t!(
                            "Beğenilerini, playlist'lerini ve takip ettiklerini görmek için giriş yap.",
                            "Sign in to see your likes, playlists and the people you follow."
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                    ui.add_space(12.0);
                    if self.login_busy {
                        ui.spinner();
                    } else {
                        let btn = egui::Button::new(
                            RichText::new(t!("Giriş yap", "Sign in"))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(ORANGE)
                        .rounding(4.0)
                        .min_size(vec2(ui.available_width(), 30.0));
                        if ui.add(btn).clicked() {
                            self.login_open = true;
                        }
                    }
                    return;
                };

                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                    draw_art(ui.painter(), r, avatar_tex, me.id);
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(RichText::new(&me.username).strong().color(TEXT)).truncate());
                        ui.label(
                            RichText::new(tf!(
                                "{} takipçi · {} takip",
                                "{} followers · {} following",
                                fmt_count(me.followers_count.unwrap_or(0)),
                                fmt_count(me.followings_count.unwrap_or(0))
                            ))
                            .size(11.0)
                            .color(MUTED),
                        );
                    });
                });
                ui.add_space(14.0);
                for lib in [
                    Library::Feed,
                    Library::Likes,
                    Library::Playlists,
                    Library::Followings,
                    Library::Followers,
                ] {
                    let selected = self.nav == Some(lib);
                    let text =
                        RichText::new(lib.title())
                            .size(14.0)
                            .color(if selected { ORANGE } else { TEXT });
                    let btn = egui::Button::new(text)
                        .fill(if selected {
                            Color32::from_gray(40)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .rounding(4.0)
                        .min_size(vec2(ui.available_width(), 30.0));
                    if ui.add(btn).clicked() {
                        self.open_library(lib);
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    if ui
                        .add(
                            egui::Label::new(RichText::new(t!("Çıkış yap", "Sign out")).color(MUTED))
                                .sense(Sense::click()),
                        )
                        .clicked()
                    {
                        self.logout();
                    }
                });
            });
    }

    fn login_window(&mut self, ctx: &egui::Context) {
        if !self.login_open {
            return;
        }
        let mut open = true;
        egui::Window::new(t!("SoundCloud hesabına giriş", "Sign in to SoundCloud"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(460.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(t!(
                        "Tarayıcındaki oturumu kullanarak giriş yaparsın:",
                        "You sign in using the session from your browser:"
                    ))
                    .color(TEXT),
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
                for step in if crate::i18n::en() { STEPS_EN } else { STEPS_TR } {
                    ui.label(RichText::new(step).size(12.0).color(MUTED));
                }
                ui.add_space(8.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.login_input)
                        .password(true)
                        .hint_text("2-xxxxxx-xxxxxxxxx-xxxxxxxxxxxx")
                        .desired_width(f32::INFINITY),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let go = ui.add_enabled(
                        !self.login_busy,
                        egui::Button::new(
                            RichText::new(t!("Giriş yap", "Sign in"))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(ORANGE)
                        .rounding(4.0),
                    );
                    if (go.clicked() || enter) && !self.login_busy {
                        self.submit_login();
                    }
                    if self.login_busy {
                        ui.spinner();
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t!(
                        "Anahtar sadece bu bilgisayarda saklanır. Hesabına tam erişim verir, kimseyle \
                             paylaşma. Çıkış yapınca silinir.",
                        "The token is stored only on this computer. It grants full access to your \
                             account, so don't share it. Signing out deletes it."
                    ))
                    .size(11.0)
                    .color(MUTED),
                );
            });
        if !open {
            self.login_open = false;
        }
    }

    fn list_error(&mut self, e: String) {
        if self.me.is_some() && (e.contains("HTTP 401") || e.contains("HTTP 403")) {
            self.notify(
                t!(
                    "Oturum geçersiz görünüyor; çıkış yapıp tekrar giriş yap",
                    "Your session looks invalid; sign out and sign in again"
                ),
                true,
            );
        } else {
            self.notify(e, true);
        }
    }

    fn empty_state(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(70.0);
            if self.searching {
                ui.spinner();
                return;
            }
            if let Some(lib) = self.nav {
                ui.label(
                    RichText::new(tf!("{} boş", "{} is empty", lib.title()))
                        .size(20.0)
                        .color(TEXT),
                );
                return;
            }
            ui.label(
                RichText::new(t!("Ne dinlemek istersin?", "What do you want to listen to?"))
                    .size(26.0)
                    .strong()
                    .color(TEXT),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!(
                    "Şarkı ya da sanatçı ara, veya bir parça / playlist / profil linki yapıştır.",
                    "Search for a track or artist, or paste a track / playlist / profile link."
                ))
                .color(MUTED),
            );
            ui.add_space(18.0);
            ui.horizontal_wrapped(|ui| {
                for tag in QUICK_TAGS {
                    let chip = egui::Button::new(RichText::new(tag).color(TEXT))
                        .fill(Color32::from_gray(40))
                        .rounding(14.0);
                    if ui.add(chip).clicked() {
                        self.query = tag.to_owned();
                        self.submit();
                    }
                }
            });
        });
    }

    /// Tek satır; tıklandıysa true.
    fn row(&mut self, ui: &mut egui::Ui, i: usize) -> bool {
        let (id, title, artist, art_url, dur, plays, preview, playable, drm, track_url, artist_url) = {
            let t = &self.results[i];
            (
                t.id,
                t.title().to_owned(),
                t.artist().to_owned(),
                t.art_url("t67x67"),
                t.duration_ms(),
                t.playback_count,
                t.is_preview(),
                t.is_playable(),
                t.is_drm_only(),
                t.permalink_url.clone(),
                t.artist_url(),
            )
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let is_cur = self.current_id() == Some(id);
        let tex = art_url.as_deref().and_then(|u| self.art_tex(u));
        let p = ui.painter().clone();
        let hovered = resp.hovered();
        if hovered || is_cur {
            p.rect_filled(rect.shrink2(vec2(0.0, 2.0)), 4.0, ROW_HOVER);
        }

        let cy = rect.center().y;
        let mut x = rect.left() + 8.0;
        let idx_rect = Rect::from_center_size(pos2(x + 10.0, cy), vec2(12.0, 12.0));
        if (hovered || is_cur) && playable {
            let icon = if is_cur && self.is_playing() {
                Icon::Pause
            } else {
                Icon::Play
            };
            icons::paint(&p, icon, idx_rect, if is_cur { ORANGE } else { TEXT });
        } else {
            p.text(
                idx_rect.center(),
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::proportional(12.0),
                MUTED,
            );
        }
        x += 30.0;

        draw_art(
            &p,
            Rect::from_min_size(pos2(x, cy - ROW_ART / 2.0), vec2(ROW_ART, ROW_ART)),
            tex,
            id,
        );
        x += ROW_ART + 12.0;

        let right = rect.right() - 12.0;
        let dur_g = p.layout_no_wrap(fmt_time(dur), FontId::monospace(12.0), MUTED);
        p.galley(
            pos2(right - dur_g.size().x, cy - dur_g.size().y / 2.0),
            dur_g,
            MUTED,
        );
        let mut stats_right = right - 60.0;
        let mut heart_hit = false;
        if self.me.is_some() {
            let liked = self.liked.contains(&id);
            let heart_rect = Rect::from_center_size(pos2(stats_right - 6.0, cy), vec2(22.0, 22.0));
            let heart = ui
                .interact(heart_rect, ui.id().with(("heart", id)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if liked {
                    t!(
                        "Beğendin · kaldırmak için SoundCloud'da aç",
                        "Liked · open on SoundCloud to unlike"
                    )
                } else {
                    t!("SoundCloud'da beğen", "Like on SoundCloud")
                });
            let color = if liked {
                ORANGE
            } else if heart.hovered() {
                TEXT
            } else if hovered {
                MUTED
            } else {
                Color32::from_gray(80)
            };
            icons::paint(&p, Icon::Heart, heart_rect.shrink(5.0), color);
            heart_hit = heart.hovered() || heart.clicked();
            if heart.clicked() {
                self.open_on_soundcloud(track_url.clone(), t!("Beğenmek", "like it"));
            }
            stats_right -= 30.0;
        }
        if let Some(n) = plays {
            let g = p.layout_no_wrap(fmt_count(n), FontId::proportional(12.0), MUTED);
            let gx = stats_right - g.size().x;
            p.galley(pos2(gx, cy - g.size().y / 2.0), g, MUTED);
            icons::paint(
                &p,
                Icon::Play,
                Rect::from_center_size(pos2(gx - 9.0, cy), vec2(7.0, 8.0)),
                MUTED,
            );
        }

        let text_w = (stats_right - 90.0 - x).max(40.0);
        p.galley(
            pos2(x, cy - 17.0),
            one_line(ui, &artist, 12.0, MUTED, text_w),
            MUTED,
        );
        let title_color = if !playable {
            Color32::from_gray(105)
        } else if is_cur {
            ORANGE
        } else {
            TEXT
        };
        p.galley(
            pos2(x, cy + 1.0),
            one_line(ui, &title, 14.0, title_color, text_w),
            title_color,
        );
        if !playable {
            let label = if drm {
                t!("DRM · çalınamaz", "DRM · not playable")
            } else {
                t!("format yok · çalınamaz", "no format · not playable")
            };
            p.text(
                pos2(x, cy + 21.0),
                Align2::LEFT_TOP,
                label,
                FontId::proportional(10.0),
                ERROR,
            );
        } else if preview {
            p.text(
                pos2(x, cy + 21.0),
                Align2::LEFT_TOP,
                t!("önizleme · 30 sn", "preview · 30 s"),
                FontId::proportional(10.0),
                ORANGE,
            );
        }
        let clicked = resp.clicked() && !heart_hit;
        let mut pick = None;
        resp.context_menu(|ui| {
            pick = Self::link_menu(ui, &track_url, &artist_url);
        });
        if let Some((url, what)) = pick {
            self.open_on_soundcloud(url, what);
        }
        clicked
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame = self.frame.wrapping_add(1);
        self.drain();
        self.poll_player();
        self.keys(ctx);
        if self.notice.as_ref().is_some_and(|n| n.2.elapsed() > NOTICE_TTL) {
            self.notice = None;
        }

        self.tick_sleep();
        if self.mini {
            self.mini_view(ctx);
        } else {
            // panel sırası önemli: üst → alt → sol kitaplık → hero (ortanın üstü) → orta
            self.header(ctx);
            self.player_bar(ctx);
            self.sidebar(ctx);
            self.hero(ctx);
            self.list(ctx);
            self.login_window(ctx);
            self.settings_window(ctx);
        }
        self.sync_discord();

        // tarayıcıda beğen/takip ettikten sonra pencereye dönünce durumları tazele
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.was_focused && self.refresh_on_focus {
            self.refresh_on_focus = false;
            self.load_account_data();
        }
        self.was_focused = focused;
        self.pump_art();

        // olay yokken yeniden çizim yok; çalarken 4 fps yeterli
        if self.loading
            || self.searching
            || self.login_busy
            || self.art_inflight > 0
            || !self.art_queue.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if self.is_playing() {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else if self.notice.is_some() || matches!(self.sleep, Sleep::At(_)) {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
}

// ---------- serbest yardımcılar ----------

fn search_msg(sc: &Sc, seq: u64, append: bool, title: Option<String>, q: String, offset: u32) -> Msg {
    let res = sc.search(&q, offset).map(|list| {
        let more = (!list.is_empty()).then(|| More::Search {
            q: q.clone(),
            offset: offset + PAGE,
        });
        (list, more)
    });
    Msg::Tracks {
        seq,
        append,
        title,
        res,
    }
}

fn lib_msg(seq: u64, append: bool, title: Option<String>, lib: Library, res: Res<LibPage>) -> Msg {
    match res {
        Ok(LibPage::Tracks(t, next)) => Msg::Tracks {
            seq,
            append,
            title,
            res: Ok((t, next.map(More::Href))),
        },
        Ok(LibPage::Entries(e, next)) => Msg::Entries {
            seq,
            append,
            title,
            res: Ok((e, next.map(|h| More::LibHref(lib, h)))),
        },
        Err(e) => Msg::Tracks {
            seq,
            append,
            title,
            res: Err(e),
        },
    }
}

fn apply_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(38, 38, 38);
    v.selection.bg_fill = ORANGE;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = ORANGE;
    v.widgets.inactive.weak_bg_fill = Color32::from_gray(42);
    v.widgets.inactive.bg_fill = Color32::from_gray(60);
    v.widgets.hovered.weak_bg_fill = Color32::from_gray(58);
    v.widgets.active.weak_bg_fill = Color32::from_gray(70);
    style.visuals = v;
    style.spacing.item_spacing = vec2(8.0, 6.0);
    use egui::TextStyle;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.0));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(20.0));
    ctx.set_style(style);
}

fn decode_art(bytes: &[u8]) -> Option<(egui::ColorImage, Color32)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let mut sum = [0u64; 3];
    for px in img.pixels() {
        sum[0] += px[0] as u64;
        sum[1] += px[1] as u64;
        sum[2] += px[2] as u64;
    }
    let n = (w as u64 * h as u64).max(1);
    let tint = Color32::from_rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8);
    let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some((image, tint))
}

fn darken(c: Color32, f: f32) -> Color32 {
    Color32::from_rgb(
        (c.r() as f32 * f) as u8,
        (c.g() as f32 * f) as u8,
        (c.b() as f32 * f) as u8,
    )
}

fn placeholder(seed: u64) -> Color32 {
    Color32::from_rgb(
        90 + (seed % 120) as u8,
        60 + ((seed >> 8) % 90) as u8,
        90 + ((seed >> 16) % 120) as u8,
    )
}

fn paint_gradient(p: &egui::Painter, r: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), left);
    mesh.colored_vertex(r.right_top(), right);
    mesh.colored_vertex(r.right_bottom(), right);
    mesh.colored_vertex(r.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}

fn draw_art(p: &egui::Painter, rect: Rect, tex: Option<TextureId>, seed: u64) {
    match tex {
        Some(t) => {
            p.image(
                t,
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            let a = placeholder(seed);
            paint_gradient(p, rect, a, darken(a, 0.45));
        }
    }
}

fn tag(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .color(color)
            .background_color(Color32::from_black_alpha(160)),
    );
}

/// Tek satır, taşarsa "…" ile kesilen metin.
fn one_line(ui: &egui::Ui, text: &str, size: f32, color: Color32, max_w: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(FontId::proportional(size), color),
    );
    job.wrap.max_width = max_w.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.fonts(|f| f.layout_job(job))
}
