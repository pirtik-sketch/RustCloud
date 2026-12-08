//! Rust, app/mod.rs, uygulama durumu ve mantığı — sayfalar, gezinme geçmişi, sıra, hesap, arka plan işleri.
//! Arayüz parçaları alt modüllerde: header, home, feed, library, listpage, pages, playerbar, queue_panel,
//! local_dialog, settings_page, mini, widgets.

mod feed;
mod header;
mod home;
mod library;
mod listpage;
mod local_dialog;
mod mini;
mod pages;
mod playerbar;
mod profile;
mod queue_panel;
mod settings_page;
mod statspage;
mod trackpage;
mod widgets;

use crate::continuer::Continuer;
use crate::desktop::{Desktop, Remote};
use crate::discord::{Activity, Discord};
use crate::eq::EqShared;
use crate::fonts::Fonts;
use crate::history;
use crate::i18n;
use crate::local::{self, LocalList};
use crate::player::{Player, Status};
use crate::sc::{Comment, Entry, EntryKind, LibPage, Library, Me, Profile, ProfileTab, Res, Sc, Track, PAGE};
use crate::session;
use crate::settings::{self, Settings, ThemePref};
use crate::theme;
use crate::util::{normalize_token, pick_next};
use crate::viz::Tap;
use eframe::egui::{self, Color32, TextureId};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ART_CACHE_MAX: usize = 220;
const ART_INFLIGHT_MAX: usize = 6;
const ART_STALE_FRAMES: u64 = 30;
const WAVE_BUCKETS: usize = 600;
const NOTICE_TTL: Duration = Duration::from_secs(6);
const HISTORY_MAX: usize = 30;
pub(crate) const QUICK_TAGS: [&str; 8] = [
    "lofi",
    "phonk",
    "deep house",
    "techno",
    "türkçe rap",
    "ambient",
    "drum and bass",
    "city pop",
];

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
        res: Res<(Vec<Entry>, Option<More>)>,
    },
    Me {
        from_disk: bool,
        res: Res<(String, Me)>,
    },
    LikedIds(Res<HashSet<u64>>),
    FollowingIds(Res<HashSet<u64>>),
    LibPlaylists(Res<Vec<Entry>>),
    LibArtists(Res<Vec<Entry>>),
    Related {
        gen: u64,
        res: Res<Vec<Track>>,
    },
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
    Update(Res<(String, String, Option<String>)>),
    UpdateInstalled(Res<std::path::PathBuf>),
    PlayOne(Res<Track>),
    LastFmToken(Res<String>),
    LastFmSession(Res<(String, String)>),
    LastFmScrobble(Res<()>),
    LikesPreview(Res<Vec<Track>>),
    HomeRelated(Res<Vec<Track>>),
    CardWave {
        id: u64,
        res: Res<Vec<f32>>,
    },
    Suggest {
        q: String,
        res: Res<Vec<String>>,
    },
    Profile {
        id: u64,
        res: Res<Profile>,
    },
    Station {
        seed: Track,
        res: Res<Vec<Track>>,
    },
    Comments {
        id: u64,
        append: bool,
        res: Res<(Vec<Comment>, Option<String>)>,
    },
}

/// Şu an dinlenen parçanın kaydı
struct Listen {
    track: Track,
    ms: u64,
    started: i64,
    now_playing_sent: bool,
}

/// Yerel liste penceresi
enum LocalDialog {
    New { name: String, tracks: Vec<Track> },
    Rename { id: u64, name: String },
    Delete { id: u64, name: String },
}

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
    fn to_u8(self) -> u8 {
        self as u8
    }
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Repeat::All,
            2 => Repeat::One,
            _ => Repeat::Off,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Home,
    Feed,
    Library,
    Tracks,
    Search,
    Settings,
    Visualizer,
    Profile,
    Track,
    Stats,
}

#[derive(Clone, Copy, PartialEq)]
enum LibTab {
    Overview,
    Likes,
    Playlists,
    Following,
    Followers,
    History,
    Local,
}

#[derive(Clone, Copy, PartialEq)]
enum SearchKind {
    Tracks,
    People,
    Playlists,
}

/// Başlık görselinin türü
#[derive(Clone, Copy, PartialEq)]
enum ArtKind {
    Image,
    Round,
}

#[derive(Clone)]
struct Page {
    view: View,
    lib_tab: LibTab,
    search_kind: SearchKind,
    search_q: String,
    label: String,
    title: String,
    art: Option<String>,
    art_kind: ArtKind,
    tracks: Vec<Track>,
    entries: Vec<Entry>,
    more: Option<More>,
    link: Option<String>,
    filter: String,
    /// yerel liste sayfasıysa listenin kimliği
    local: Option<u64>,
    /// profil sayfası: kişi, sekme, yüklenen bilgi
    user: Option<u64>,
    prof_tab: ProfileTab,
    profile: Option<Box<Profile>>,
    /// parça sayfası: parça, yorumlar (tracks = benzer parçalar)
    track: Option<Box<Track>>,
    comments: Vec<Comment>,
    comments_more: Option<String>,
    comments_busy: bool,
}

impl Page {
    fn simple(view: View) -> Self {
        Self {
            view,
            lib_tab: LibTab::Overview,
            search_kind: SearchKind::Tracks,
            search_q: String::new(),
            label: String::new(),
            title: String::new(),
            art: None,
            art_kind: ArtKind::Image,
            tracks: Vec::new(),
            entries: Vec::new(),
            more: None,
            link: None,
            filter: String::new(),
            local: None,
            user: None,
            prof_tab: ProfileTab::All,
            profile: None,
            track: None,
            comments: Vec::new(),
            comments_more: None,
            comments_busy: false,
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
    eq: Arc<EqShared>,
    tap: Arc<Tap>,
    cont: Continuer,
    desktop: Desktop,

    // gezinme
    page: Page,
    back_stack: Vec<Page>,
    fwd_stack: Vec<Page>,
    scroll_reset: bool,
    query: String,
    focus_search: bool,
    search_seq: u64,
    searching: bool,
    selected: Option<u64>,

    // hesap ve kitaplık
    me: Option<Me>,
    login_open: bool,
    login_input: String,
    login_busy: bool,
    liked: HashSet<u64>,
    following: HashSet<u64>,
    lib_playlists: Vec<Entry>,
    lib_artists: Vec<Entry>,
    refresh_on_focus: bool,
    was_focused: bool,
    history: Vec<Track>,
    likes_preview: Vec<Track>,
    home_related: Vec<Track>,

    // kartlardaki dalga formları
    waves: HashMap<u64, Vec<f32>>,
    wave_queue: VecDeque<(u64, String)>,
    wave_pending: HashSet<u64>,
    wave_inflight: usize,
    carousel_jump: HashMap<egui::Id, f32>,

    // yerel listeler, devam kaydı, arama önerileri
    locals: Vec<LocalList>,
    local_dialog: Option<LocalDialog>,
    resume_pos: Option<(u64, u64)>,
    resume_saved: Instant,
    resume_dirty: bool,
    /// hazırlanan sıradaki parça geçersiz (sıra/karıştırma değişti ya da elle parça başlatıldı)
    plan_reset: bool,
    plan_sig: (usize, bool, u8),
    cache_usage: Option<(usize, u64)>,

    // dinleme kaydı (istatistik + Last.fm)
    listen: Option<Listen>,
    listen_tick: Instant,
    stats_period: u8,
    stats_view: Option<(u8, Rc<crate::stats::Summary>)>,
    stats_clear_armed: bool,
    lastfm_token: Option<String>,
    lastfm_busy: bool,
    lastfm_err_shown: bool,
    suggest: Vec<String>,
    suggest_q: String,
    suggest_due: Option<Instant>,
    suggest_sel: Option<usize>,
    suggest_rect: Option<egui::Rect>,

    // ayarlar ve masaüstü
    settings: Settings,
    settings_filter: String,
    fonts: Fonts,
    discord: Discord,
    discord_key: Option<(u64, bool, i64)>,
    update: Option<(String, String)>,
    update_checking: bool,
    /// bu platformun exe indirme adresi (varsa uygulama içinden güncellenir)
    update_asset: Option<String>,
    update_progress: Option<Arc<AtomicU32>>,
    update_ready: Option<std::path::PathBuf>,
    sleep: Sleep,
    mini: bool,
    full_size: egui::Vec2,
    queue_open: bool,
    shortcuts_open: bool,
    start_hidden: bool,
    system_dark: Option<bool>,

    // çalma
    queue: Arc<Vec<Track>>,
    cur: Option<usize>,
    gen: u64,
    loading: bool,
    load_progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    wave: Option<(u64, Vec<f32>)>,
    badge: String,
    autoplay_pending: bool,
    shuffle: bool,
    repeat: Repeat,
    volume: f32,
    muted: bool,

    // görselleştirici
    viz_bands: Vec<f32>,
    viz_scope: Vec<f32>,

    // kapak önbelleği
    art: HashMap<String, ArtSlot>,
    art_queue: VecDeque<String>,
    art_inflight: usize,

    notice: Option<(String, bool, Instant)>,
    rng: u64,
    frame: u64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let fonts = Fonts::install(&ctx);
        let settings = settings::load();
        i18n::apply(settings.lang);
        let (tx, rx) = mpsc::channel();
        let eq = EqShared::new(settings.eq);
        let tap = Tap::new();
        let repaint_ctx = ctx.clone();
        let player = Player::new(
            Arc::new(move || repaint_ctx.request_repaint()),
            eq.clone(),
            tap.clone(),
        );
        player.set_volume(settings.volume * settings.volume);
        player.set_speed(settings.speed, settings.keep_pitch);
        player.set_reverb(settings.reverb, settings.room);
        player.set_pan8d(if settings.pan8d { settings.pan8d_rate } else { 0.0 });
        let rng = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9)
            | 1;
        let sc = Arc::new(Sc::new());
        let cont = Continuer::new(sc.clone(), player.clone());
        let stored = session::load();
        let start_hidden = std::env::args().any(|a| a == "--tray");
        let mut app = Self {
            ctx,
            sc,
            player,
            pstat: Status::default(),
            tx,
            rx,
            eq,
            tap,
            cont,
            desktop: Desktop::new(),
            page: Page::simple(View::Home),
            back_stack: Vec::new(),
            fwd_stack: Vec::new(),
            scroll_reset: false,
            query: String::new(),
            focus_search: false,
            search_seq: 0,
            searching: false,
            selected: None,
            me: None,
            login_open: false,
            login_input: String::new(),
            login_busy: stored.is_some(),
            liked: HashSet::new(),
            following: HashSet::new(),
            lib_playlists: Vec::new(),
            lib_artists: Vec::new(),
            refresh_on_focus: false,
            was_focused: true,
            history: history::load(),
            likes_preview: Vec::new(),
            home_related: Vec::new(),
            waves: HashMap::new(),
            wave_queue: VecDeque::new(),
            wave_pending: HashSet::new(),
            wave_inflight: 0,
            carousel_jump: HashMap::new(),
            locals: local::load_lists(),
            local_dialog: None,
            resume_pos: None,
            resume_saved: Instant::now(),
            resume_dirty: false,
            plan_reset: false,
            plan_sig: (0, false, 0),
            cache_usage: None,
            listen: None,
            listen_tick: Instant::now(),
            stats_period: 1,
            stats_view: None,
            stats_clear_armed: false,
            lastfm_token: None,
            lastfm_busy: false,
            lastfm_err_shown: false,
            suggest: Vec::new(),
            suggest_q: String::new(),
            suggest_due: None,
            suggest_sel: None,
            suggest_rect: None,
            shuffle: settings.shuffle,
            repeat: Repeat::from_u8(settings.repeat),
            volume: settings.volume,
            settings,
            settings_filter: String::new(),
            fonts,
            discord: Discord::new(),
            discord_key: None,
            update: None,
            update_checking: false,
            update_asset: None,
            update_progress: None,
            update_ready: None,
            sleep: Sleep::Off,
            mini: false,
            full_size: egui::vec2(1280.0, 800.0),
            queue_open: false,
            shortcuts_open: false,
            start_hidden,
            system_dark: None,
            queue: Arc::new(Vec::new()),
            cur: None,
            gen: 0,
            loading: false,
            load_progress: Arc::new(AtomicU32::new(0)),
            cancel: Arc::new(AtomicBool::new(false)),
            wave: None,
            badge: String::new(),
            autoplay_pending: false,
            muted: false,
            viz_bands: vec![0.0; 48],
            viz_scope: Vec::new(),
            art: HashMap::new(),
            art_queue: VecDeque::new(),
            art_inflight: 0,
            notice: None,
            rng,
            frame: 0,
        };
        app.apply_theme();
        if app.settings.resume {
            app.restore_resume();
        }
        if app.settings.auto_update {
            app.check_update();
        }
        if let Some(token) = stored {
            app.verify_token(token, true);
        } else {
            app.load_home_related();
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
        if let Some((id, ms)) = self.resume_pos {
            if !self.loading && self.pstat.gen != self.gen && self.current_id() == Some(id) {
                return ms;
            }
        }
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

    fn save_settings(&mut self) {
        self.settings.volume = self.volume;
        self.settings.shuffle = self.shuffle;
        self.settings.repeat = self.repeat.to_u8();
        settings::save(&self.settings);
    }

    fn apply_theme(&mut self) {
        let dark = match self.settings.theme {
            ThemePref::Dark => true,
            ThemePref::Light => false,
            ThemePref::System => self.system_dark.unwrap_or(true),
        };
        theme::set(&self.ctx, dark, theme::from_u32(self.settings.accent));
    }

    /// Yeni sürümü uygulama içinden indir ve yerleştir; indirme adresi yoksa sayfayı aç
    fn start_update(&mut self) {
        if let Some(exe) = self.update_ready.clone() {
            self.save_resume_now();
            if let Err(e) = crate::updater::restart(&exe) {
                self.notify(tf!("Yeniden başlatılamadı: {}", "Couldn't restart: {}", e), true);
            }
            return;
        }
        if self.update_progress.is_some() {
            return;
        }
        let Some(url) = self.update_asset.clone() else {
            if let Some((_, page)) = self.update.clone() {
                self.ctx.open_url(egui::OpenUrl::new_tab(page));
            }
            return;
        };
        let progress = Arc::new(AtomicU32::new(0));
        self.update_progress = Some(progress.clone());
        let sc = self.sc.clone();
        self.spawn(move || Msg::UpdateInstalled(crate::updater::download_and_install(&sc, &url, &progress)));
    }

    /// Başlıkta/ayarlarda gösterilecek güncelleme yazısı
    fn update_label(&self) -> Option<String> {
        let (tag, _) = self.update.as_ref()?;
        Some(if self.update_ready.is_some() {
            tf!("{} hazır · yeniden başlat", "{} ready · restart", tag)
        } else if let Some(p) = &self.update_progress {
            tf!("İndiriliyor %{}", "Downloading {}%", p.load(Relaxed) / 10)
        } else {
            tf!("Yeni sürüm: {} · güncelle", "New version: {} · update", tag)
        })
    }

    fn check_update(&mut self) {
        self.update_checking = true;
        let sc = self.sc.clone();
        self.spawn(move || Msg::Update(sc.latest_release()));
    }

    // ---------- gezinme ----------

    fn navigate(&mut self, page: Page) {
        let old = std::mem::replace(&mut self.page, page);
        self.back_stack.push(old);
        if self.back_stack.len() > HISTORY_MAX {
            self.back_stack.remove(0);
        }
        self.fwd_stack.clear();
        self.scroll_reset = true;
        self.selected = None;
    }

    fn go_back(&mut self) {
        if let Some(prev) = self.back_stack.pop() {
            let cur = std::mem::replace(&mut self.page, prev);
            self.fwd_stack.push(cur);
            self.search_seq += 1;
            self.searching = false;
            self.scroll_reset = true;
        }
    }

    fn go_forward(&mut self) {
        if let Some(next) = self.fwd_stack.pop() {
            let cur = std::mem::replace(&mut self.page, next);
            self.back_stack.push(cur);
            self.search_seq += 1;
            self.searching = false;
            self.scroll_reset = true;
        }
    }

    fn go_home(&mut self) {
        if self.page.view != View::Home {
            self.navigate(Page::simple(View::Home));
        }
    }

    fn set_speed(&mut self, v: f32) {
        self.settings.speed = (v.clamp(0.5, 2.0) * 100.0).round() / 100.0;
        self.apply_fx();
        self.save_settings();
    }

    /// Hız, yankı ve 8D ayarlarını ses motoruna uygula
    fn apply_fx(&mut self) {
        let s = &self.settings;
        self.player.set_speed(s.speed, s.keep_pitch);
        self.player.set_reverb(s.reverb, s.room);
        self.player.set_pan8d(if s.pan8d { s.pan8d_rate } else { 0.0 });
    }

    /// Hazır efekt ayarları: 0 normal, 1 slowed + reverb, 2 nightcore, 3 8D
    fn fx_preset(&mut self, k: u8) {
        let s = &mut self.settings;
        match k {
            1 => {
                s.speed = 0.8;
                s.keep_pitch = false;
                s.reverb = 0.45;
                s.room = 0.85;
                s.pan8d = false;
            }
            2 => {
                s.speed = 1.25;
                s.keep_pitch = false;
                s.reverb = 0.0;
                s.pan8d = false;
            }
            3 => {
                s.pan8d = true;
                s.reverb = s.reverb.max(0.25);
                s.room = s.room.max(0.7);
            }
            _ => {
                s.speed = 1.0;
                s.reverb = 0.0;
                s.pan8d = false;
            }
        }
        self.apply_fx();
        self.save_settings();
    }

    /// Şu an hangi hazır ayara denk geliyor
    fn fx_preset_now(&self) -> Option<u8> {
        let s = &self.settings;
        let eq = |a: f32, b: f32| (a - b).abs() < 0.01;
        if eq(s.speed, 1.0) && s.reverb == 0.0 && !s.pan8d {
            Some(0)
        } else if eq(s.speed, 0.8) && !s.keep_pitch && eq(s.reverb, 0.45) && !s.pan8d {
            Some(1)
        } else if eq(s.speed, 1.25) && !s.keep_pitch && s.reverb == 0.0 && !s.pan8d {
            Some(2)
        } else if s.pan8d && eq(s.speed, 1.0) {
            Some(3)
        } else {
            None
        }
    }

    fn open_settings(&mut self) {
        self.cache_usage = None;
        if self.page.view != View::Settings {
            self.navigate(Page::simple(View::Settings));
        }
    }

    fn open_visualizer(&mut self) {
        if self.page.view != View::Visualizer {
            self.navigate(Page::simple(View::Visualizer));
        }
    }

    fn open_feed(&mut self) {
        let Some(me_id) = self.me.as_ref().map(|m| m.id) else {
            self.login_open = true;
            return;
        };
        let mut page = Page::simple(View::Feed);
        page.title = t!("Akış", "Feed").to_owned();
        self.search_seq += 1;
        self.searching = true;
        let seq = self.search_seq;
        self.navigate(page);
        let sc = self.sc.clone();
        self.spawn(move || lib_msg(seq, false, Library::Feed, sc.library(Library::Feed, me_id)));
    }

    /// Kitaplık sekmesi (aynı sayfada sekme değiştirmek geçmişe eklenmez)
    fn open_lib_tab(&mut self, tab: LibTab) {
        let logged = self.me.as_ref().map(|m| m.id);
        if logged.is_none() && !matches!(tab, LibTab::History | LibTab::Overview | LibTab::Local) {
            self.login_open = true;
            return;
        }
        let mut page = Page::simple(View::Library);
        page.lib_tab = tab;
        if self.page.view == View::Library {
            self.search_seq += 1;
            self.searching = false;
            self.page = page;
            self.scroll_reset = true;
        } else {
            self.navigate(page);
        }
        let lib = match tab {
            LibTab::Overview => {
                self.load_library_lists();
                return;
            }
            LibTab::History => {
                self.page.tracks = self.history.clone();
                return;
            }
            LibTab::Local => return,
            LibTab::Likes => Library::Likes,
            LibTab::Playlists => Library::Playlists,
            LibTab::Following => Library::Followings,
            LibTab::Followers => Library::Followers,
        };
        let Some(me_id) = logged else { return };
        self.search_seq += 1;
        self.searching = true;
        let seq = self.search_seq;
        let sc = self.sc.clone();
        self.spawn(move || lib_msg(seq, false, lib, sc.library(lib, me_id)));
    }

    /// Yeni liste sayfası aç ve içeriğini arka planda yükle.
    fn open_tracks(
        &mut self,
        page: Page,
        job: impl FnOnce(&Sc) -> Res<(Vec<Track>, Option<More>)> + Send + 'static,
    ) {
        self.search_seq += 1;
        self.searching = true;
        let seq = self.search_seq;
        self.navigate(page);
        let sc = self.sc.clone();
        self.spawn(move || Msg::Tracks {
            seq,
            append: false,
            title: None,
            res: job(&sc),
        });
    }

    // ---------- arama ----------

    fn submit_search(&mut self) {
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        if q.contains("soundcloud.com/") {
            let mut page = Page::simple(View::Tracks);
            page.label = t!("Bağlantı", "Link").to_owned();
            page.title = q.clone();
            page.link = Some(q.clone());
            self.search_seq += 1;
            self.searching = true;
            let seq = self.search_seq;
            self.navigate(page);
            let sc = self.sc.clone();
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
            return;
        }
        let mut page = Page::simple(View::Search);
        page.search_q = q;
        self.navigate(page);
        self.run_search(SearchKind::Tracks);
    }

    /// Arama sayfasında tür değiştir/yeniden yükle
    fn run_search(&mut self, kind: SearchKind) {
        let q = self.page.search_q.clone();
        self.page.search_kind = kind;
        self.page.tracks.clear();
        self.page.entries.clear();
        self.page.more = None;
        self.scroll_reset = true;
        self.search_seq += 1;
        self.searching = true;
        let seq = self.search_seq;
        let sc = self.sc.clone();
        match kind {
            SearchKind::Tracks => self.spawn(move || Msg::Tracks {
                seq,
                append: false,
                title: None,
                res: search_page(&sc, q, 0),
            }),
            SearchKind::People => self.spawn(move || Msg::Entries {
                seq,
                append: false,
                res: sc.search_entries("users", &q).map(|e| (e, None)),
            }),
            SearchKind::Playlists => self.spawn(move || Msg::Entries {
                seq,
                append: false,
                res: sc
                    .search_entries("playlists_without_albums", &q)
                    .map(|e| (e, None)),
            }),
        }
    }

    fn load_more(&mut self) {
        if self.searching {
            return;
        }
        let Some(more) = self.page.more.take() else { return };
        let (seq, sc) = (self.search_seq, self.sc.clone());
        self.searching = true;
        match more {
            More::Search { q, offset } => self.spawn(move || Msg::Tracks {
                seq,
                append: true,
                title: None,
                res: search_page(&sc, q, offset),
            }),
            More::Href(href) => self.spawn(move || Msg::Tracks {
                seq,
                append: true,
                title: None,
                res: sc.tracks_next(&href).map(|(t, n)| (t, n.map(More::Href))),
            }),
            More::LibHref(lib, href) => {
                self.spawn(move || lib_msg(seq, true, lib, sc.library_next(lib, &href)))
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
        self.lib_playlists.clear();
        self.lib_artists.clear();
        self.refresh_on_focus = false;
        self.back_stack.clear();
        self.fwd_stack.clear();
        self.page = Page::simple(View::Home);
        self.likes_preview.clear();
        self.notify(t!("Çıkış yapıldı", "Signed out"), false);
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

    fn load_likes_preview(&self) {
        let Some(me_id) = self.me.as_ref().map(|m| m.id) else {
            return;
        };
        let sc = self.sc.clone();
        self.spawn(move || {
            Msg::LikesPreview(sc.library(Library::Likes, me_id).map(|p| match p {
                LibPage::Tracks(t, _) => t,
                LibPage::Entries(..) => Vec::new(),
            }))
        });
    }

    /// Ana sayfadaki "beğendiklerine benzer" rafı: son beğeniye ya da son çalınana göre
    fn load_home_related(&self) {
        let seed = self.likes_preview.first().or(self.history.first()).map(|t| t.id);
        let Some(id) = seed else { return };
        let sc = self.sc.clone();
        self.spawn(move || Msg::HomeRelated(sc.related(id)));
    }

    /// Bir rafın/listenin parçalarını sıra yapıp i. parçayı çal
    fn play_list(&mut self, tracks: Vec<Track>, i: usize) {
        let Some(t) = tracks.get(i).cloned() else { return };
        if !self.check_playable(&t) {
            return;
        }
        if self.current_id() == Some(t.id) && !self.loading {
            self.toggle();
            return;
        }
        self.queue = Arc::new(tracks);
        self.start(i);
    }

    fn clear_history(&mut self) {
        self.history.clear();
        history::save(&self.history);
        if self.page.view == View::Library && self.page.lib_tab == LibTab::History {
            self.page.tracks.clear();
        }
    }

    /// Kart için dalga formu (yoksa sıraya alır)
    fn card_wave(&mut self, t: &Track) -> Option<Vec<f32>> {
        if let Some(w) = self.waves.get(&t.id) {
            return Some(w.clone());
        }
        if !self.wave_pending.contains(&t.id) {
            if let Some(url) = t.waveform_json_url() {
                self.wave_pending.insert(t.id);
                self.wave_queue.push_back((t.id, url));
            }
        }
        None
    }

    fn pump_waves(&mut self) {
        while self.wave_inflight < 4 {
            let Some((id, url)) = self.wave_queue.pop_front() else {
                break;
            };
            self.wave_inflight += 1;
            let sc = self.sc.clone();
            self.spawn(move || Msg::CardWave {
                id,
                res: sc.waveform(&url, 400),
            });
        }
    }

    fn load_library_lists(&self) {
        let Some(me_id) = self.me.as_ref().map(|m| m.id) else {
            return;
        };
        let sc = self.sc.clone();
        self.spawn(move || {
            Msg::LibPlaylists(sc.library(Library::Playlists, me_id).map(|p| match p {
                LibPage::Entries(e, _) => e,
                LibPage::Tracks(..) => Vec::new(),
            }))
        });
        let sc = self.sc.clone();
        self.spawn(move || {
            Msg::LibArtists(sc.library(Library::Followings, me_id).map(|p| match p {
                LibPage::Entries(e, _) => e,
                LibPage::Tracks(..) => Vec::new(),
            }))
        });
    }

    fn open_entry(&mut self, entry: Entry) {
        if let EntryKind::User(id) = entry.kind {
            let art = entry
                .art_url
                .as_ref()
                .map(|u| u.replacen("-t67x67.", "-t500x500.", 1));
            self.open_profile(id, entry.title.clone(), art, entry.url.clone());
            return;
        }
        let mut page = Page::simple(View::Tracks);
        page.title = entry.title.clone();
        page.link = entry.url.clone();
        page.art = entry
            .art_url
            .as_ref()
            .map(|u| u.replacen("-t67x67.", "-t500x500.", 1));
        match entry.kind {
            EntryKind::Playlist(_) => {
                page.label = t!("Çalma listesi", "Playlist").to_owned();
                page.art_kind = ArtKind::Image;
            }
            EntryKind::User(_) => {
                page.label = t!("Sanatçı", "Artist").to_owned();
                page.art_kind = ArtKind::Round;
            }
        }
        let kind = entry.kind;
        self.open_tracks(page, move |sc| {
            sc.open_entry(kind).map(|(t, n)| (t, n.map(More::Href)))
        });
    }

    /// Parçanın sanatçısının sayfasını uygulama içinde aç
    fn open_artist_of(&mut self, track: &Track) {
        let Some(uid) = track.artist_id() else { return };
        let entry = Entry {
            kind: EntryKind::User(uid),
            title: track.artist().to_owned(),
            subtitle: String::new(),
            art_url: track
                .user
                .as_ref()
                .and_then(|u| u.avatar_url.clone())
                .map(|u| u.replacen("-large.", "-t67x67.", 1)),
            url: track.artist_url(),
        };
        self.open_entry(entry);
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

    fn copy(&mut self, text: String) {
        self.ctx.copy_text(text);
        self.notify(t!("Panoya kopyalandı", "Copied to clipboard"), false);
    }

    // ---------- dinleme kaydı, istatistik, Last.fm ----------

    fn lastfm_creds(&self) -> Option<crate::lastfm::Creds> {
        let s = &self.settings;
        (s.lastfm_on && !s.lastfm_session.is_empty() && !s.lastfm_key.is_empty()).then(|| {
            crate::lastfm::Creds {
                key: s.lastfm_key.trim().to_owned(),
                secret: s.lastfm_secret.trim().to_owned(),
                session: s.lastfm_session.clone(),
            }
        })
    }

    /// Her karede: çalınan süreyi say, parça değişince kaydı kapat
    fn tick_listen(&mut self) {
        let now = Instant::now();
        // pencere uzun süre çizilmediyse (tepsi) aradaki süre en fazla 10 dk sayılır
        let dt = now.duration_since(self.listen_tick).min(Duration::from_secs(600));
        self.listen_tick = now;
        let cur = self.current().cloned();
        let same = matches!((&self.listen, &cur), (Some(l), Some(t)) if l.track.id == t.id);
        if !same {
            self.commit_listen();
            if let Some(t) = cur {
                self.listen = Some(Listen {
                    track: t,
                    ms: 0,
                    started: pages::now_unix(),
                    now_playing_sent: false,
                });
            }
        }
        if !self.is_playing() {
            return;
        }
        let mut np: Option<Track> = None;
        if let Some(l) = &mut self.listen {
            l.ms += dt.as_millis() as u64;
            if !l.now_playing_sent && l.ms > 5000 {
                l.now_playing_sent = true;
                np = Some(l.track.clone());
            }
        }
        if let (Some(t), Some(c)) = (np, self.lastfm_creds()) {
            let (artist, title) = t.scrobble_names();
            let dur = t.duration_ms() / 1000;
            std::thread::spawn(move || {
                let _ = crate::lastfm::now_playing(&c, &artist, &title, dur);
            });
        }
    }

    fn commit_listen(&mut self) {
        let Some(l) = self.listen.take() else { return };
        if l.ms < crate::stats::MIN_MS {
            return;
        }
        let t = &l.track;
        crate::stats::append(&crate::stats::Play {
            ts: l.started,
            id: t.id,
            title: t.title().to_owned(),
            artist: t.artist().to_owned(),
            artist_id: t.artist_id(),
            art: t.art_url("t300x300"),
            ms: l.ms,
        });
        self.stats_view = None;
        if let Some(c) = self.lastfm_creds() {
            if crate::lastfm::should_scrobble(t.duration_ms(), l.ms) {
                let (artist, title) = t.scrobble_names();
                let (ts, dur) = (l.started, t.duration_ms() / 1000);
                self.spawn(move || {
                    Msg::LastFmScrobble(crate::lastfm::scrobble(&c, &artist, &title, ts, dur))
                });
            }
        }
    }

    fn open_stats(&mut self) {
        self.stats_view = None;
        self.stats_clear_armed = false;
        self.navigate(Page::simple(View::Stats));
    }

    fn stats_summary(&mut self) -> Rc<crate::stats::Summary> {
        if let Some((p, s)) = &self.stats_view {
            if *p == self.stats_period {
                return s.clone();
            }
        }
        let now = pages::now_unix();
        let since = match self.stats_period {
            0 => now - 7 * 86_400,
            1 => now - 30 * 86_400,
            2 => now - 365 * 86_400,
            _ => 0,
        };
        let s = Rc::new(crate::stats::summarize(
            &crate::stats::load(),
            since,
            now,
            crate::stats::local_offset(),
            30,
        ));
        self.stats_view = Some((self.stats_period, s.clone()));
        s
    }

    fn play_by_id(&mut self, id: u64) {
        let sc = self.sc.clone();
        self.spawn(move || Msg::PlayOne(sc.track_by_id(id)));
    }

    /// Last.fm bağlantısı 1. adım: jeton al, onay sayfasını aç
    fn lastfm_connect(&mut self) {
        let (key, secret) = (
            self.settings.lastfm_key.trim().to_owned(),
            self.settings.lastfm_secret.trim().to_owned(),
        );
        if key.is_empty() || secret.is_empty() {
            self.notify(
                t!(
                    "Önce API anahtarını ve gizli anahtarı gir",
                    "Enter the API key and shared secret first"
                ),
                true,
            );
            return;
        }
        self.save_settings();
        self.lastfm_busy = true;
        self.spawn(move || Msg::LastFmToken(crate::lastfm::get_token(&key, &secret)));
    }

    /// 2. adım: kullanıcı tarayıcıda onayladıktan sonra
    fn lastfm_finish(&mut self) {
        let Some(token) = self.lastfm_token.clone() else {
            return;
        };
        let (key, secret) = (
            self.settings.lastfm_key.trim().to_owned(),
            self.settings.lastfm_secret.trim().to_owned(),
        );
        self.lastfm_busy = true;
        self.spawn(move || Msg::LastFmSession(crate::lastfm::get_session(&key, &secret, &token)));
    }

    fn lastfm_disconnect(&mut self) {
        self.settings.lastfm_session.clear();
        self.settings.lastfm_user.clear();
        self.lastfm_token = None;
        self.save_settings();
    }

    // ---------- parça sayfası ----------

    fn open_track(&mut self, t: Track) {
        let mut page = Page::simple(View::Track);
        page.title = t.title().to_owned();
        page.label = t.artist().to_owned();
        page.link = t.permalink_url.clone();
        page.art = t.art_url("t500x500");
        page.comments_busy = true;
        let id = t.id;
        page.track = Some(Box::new(t));
        // benzer parçalar sayfanın parça listesine gelir
        self.open_tracks(page, move |sc| sc.related(id).map(|l| (l, None)));
        let sc = self.sc.clone();
        self.spawn(move || Msg::Comments {
            id,
            append: false,
            res: sc.comments(id),
        });
    }

    fn load_more_comments(&mut self) {
        if self.page.comments_busy {
            return;
        }
        let (Some(href), Some(id)) = (
            self.page.comments_more.take(),
            self.page.track.as_ref().map(|t| t.id),
        ) else {
            return;
        };
        self.page.comments_busy = true;
        let sc = self.sc.clone();
        self.spawn(move || Msg::Comments {
            id,
            append: true,
            res: sc.comments_next(&href),
        });
    }

    // ---------- profil ----------

    fn open_profile(&mut self, id: u64, name: String, art: Option<String>, url: Option<String>) {
        let mut page = Page::simple(View::Profile);
        page.user = Some(id);
        page.title = name;
        page.art = art;
        page.art_kind = ArtKind::Round;
        page.link = url;
        page.label = t!("Sanatçı", "Artist").to_owned();
        self.navigate(page);
        let sc = self.sc.clone();
        self.spawn(move || Msg::Profile {
            id,
            res: sc.profile(id),
        });
        self.load_profile_tab(ProfileTab::All);
    }

    /// Profil sekmesini değiştir/yükle (aynı sayfada kalır, geçmişe eklenmez)
    fn load_profile_tab(&mut self, tab: ProfileTab) {
        let Some(id) = self.page.user else { return };
        self.page.prof_tab = tab;
        self.page.tracks.clear();
        self.page.entries.clear();
        self.page.more = None;
        self.page.filter.clear();
        self.search_seq += 1;
        self.searching = true;
        let seq = self.search_seq;
        let lib = if tab.is_tracks() {
            Library::Likes
        } else {
            Library::Playlists
        };
        let sc = self.sc.clone();
        self.spawn(move || lib_msg(seq, false, lib, sc.profile_tab(id, tab)));
    }

    /// Sanatçı istasyonu: öne çıkan/ilk parça + benzerleri
    fn start_station(&mut self) {
        let seed = self
            .page
            .profile
            .as_ref()
            .and_then(|p| p.spotlight.iter().find(|t| t.is_playable()).cloned())
            .or_else(|| self.page.tracks.iter().find(|t| t.is_playable()).cloned());
        let Some(seed) = seed else {
            self.notify(
                t!(
                    "İstasyon için çalınabilir parça yok",
                    "No playable track for a station"
                ),
                true,
            );
            return;
        };
        let sc = self.sc.clone();
        let id = seed.id;
        self.notify(t!("İstasyon hazırlanıyor…", "Preparing the station…"), false);
        self.spawn(move || Msg::Station {
            seed,
            res: sc.related(id),
        });
    }

    // ---------- yerel listeler ----------

    fn local_names(&self) -> Vec<(u64, String)> {
        self.locals.iter().map(|l| (l.id, l.name.clone())).collect()
    }

    fn save_locals(&mut self) {
        local::save_lists(&self.locals);
        // açık olan yerel liste sayfasını tazele
        if let Some(id) = self.page.local {
            match self.locals.iter().find(|l| l.id == id) {
                Some(l) => {
                    self.page.title = l.name.clone();
                    self.page.tracks = l.tracks.clone();
                    self.page.art = l.art_url();
                }
                None => self.go_back(),
            }
        }
    }

    fn open_local(&mut self, id: u64) {
        let Some(l) = self.locals.iter().find(|l| l.id == id) else {
            return;
        };
        let mut page = Page::simple(View::Tracks);
        page.label = t!("Yerel liste", "Local playlist").to_owned();
        page.title = l.name.clone();
        page.tracks = l.tracks.clone();
        page.art = l.art_url();
        page.local = Some(id);
        self.navigate(page);
    }

    fn create_local(&mut self, name: String, tracks: Vec<Track>) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let id = self.locals.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        let mut list = LocalList {
            id,
            name: name.clone(),
            tracks: Vec::new(),
        };
        for t in tracks {
            local::add_track(&mut list, t);
        }
        let n = list.tracks.len();
        self.locals.push(list);
        self.save_locals();
        if n > 0 {
            self.notify(
                tf!(
                    "“{}” oluşturuldu, {} parça",
                    "Created “{}” with {} tracks",
                    name,
                    n
                ),
                false,
            );
        } else {
            self.notify(tf!("“{}” oluşturuldu", "Created “{}”", name), false);
        }
    }

    fn add_to_local(&mut self, id: u64, t: Track) {
        let Some(l) = self.locals.iter_mut().find(|l| l.id == id) else {
            return;
        };
        let name = l.name.clone();
        if local::add_track(l, t) {
            self.save_locals();
            self.notify(tf!("“{}” listesine eklendi", "Added to “{}”", name), false);
        } else {
            self.notify(tf!("Zaten “{}” listesinde", "Already in “{}”", name), false);
        }
    }

    fn remove_from_local(&mut self, id: u64, track_id: u64) {
        if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
            l.tracks.retain(|t| t.id != track_id);
            self.save_locals();
        }
    }

    fn rename_local(&mut self, id: u64, name: String) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        if let Some(l) = self.locals.iter_mut().find(|l| l.id == id) {
            l.name = name;
            self.save_locals();
        }
    }

    fn delete_local(&mut self, id: u64) {
        self.locals.retain(|l| l.id != id);
        self.save_locals();
        self.notify(t!("Liste silindi", "Playlist deleted"), false);
    }

    // ---------- kaldığın yerden devam ----------

    fn restore_resume(&mut self) {
        let r = local::load_resume();
        if r.queue.is_empty() || r.cur >= r.queue.len() {
            return;
        }
        let id = r.queue[r.cur].id;
        self.queue = Arc::new(r.queue);
        self.cur = Some(r.cur);
        self.resume_pos = Some((id, r.pos_ms));
        if let Some(t) = self.current().cloned() {
            self.badge = t.transcoding_badge();
            self.fetch_wave(&t);
        }
    }

    fn save_resume_now(&mut self) {
        self.resume_saved = Instant::now();
        self.resume_dirty = false;
        if !self.settings.resume {
            return;
        }
        let r = match self.cur {
            Some(c) if c < self.queue.len() => local::resume_of(&self.queue, c, self.pos_ms()),
            _ => local::Resume::default(),
        };
        local::save_resume(&r);
    }

    /// Çalarken 15 sn'de bir, parça değiştiyse 2 sn içinde kaydet
    fn tick_resume(&mut self) {
        let every = if self.resume_dirty {
            Duration::from_secs(2)
        } else {
            Duration::from_secs(15)
        };
        if (self.is_playing() || self.resume_dirty) && self.resume_saved.elapsed() > every {
            self.save_resume_now();
        }
    }

    // ---------- arama önerileri ----------

    /// Arama kutusu yazıldıkça çağrılır: 250 ms bekleyip öneri iste
    fn query_changed(&mut self) {
        let q = self.query.trim();
        if q.chars().count() < 2 || q.contains("soundcloud.com") {
            self.suggest.clear();
            self.suggest_q.clear();
            self.suggest_due = None;
            return;
        }
        self.suggest_due = Some(Instant::now() + Duration::from_millis(250));
        self.ctx.request_repaint_after(Duration::from_millis(260));
    }

    fn pump_suggest(&mut self) {
        let Some(due) = self.suggest_due else { return };
        let now = Instant::now();
        if now < due {
            self.ctx.request_repaint_after(due - now);
            return;
        }
        self.suggest_due = None;
        let q = self.query.trim().to_owned();
        if q == self.suggest_q {
            return;
        }
        self.suggest_q = q.clone();
        let sc = self.sc.clone();
        self.spawn(move || {
            let res = sc.suggest(&q);
            Msg::Suggest { q, res }
        });
    }

    // ---------- çalma ----------

    fn start(&mut self, i: usize) {
        let Some(track) = self.queue.get(i).cloned() else {
            return;
        };
        self.cur = Some(i);
        self.resume_dirty = true;
        self.plan_reset = true;
        self.gen += 1;
        let gen = self.gen;
        self.cancel.store(true, Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.load_progress = Arc::new(AtomicU32::new(0));
        self.loading = true;
        self.badge = track.transcoding_badge();
        self.player.stop();
        let (sc, cancel, progress) = (self.sc.clone(), self.cancel.clone(), self.load_progress.clone());
        let t = track.clone();
        let keep = self.settings.cache_tracks as usize;
        self.spawn(move || Msg::Audio {
            gen,
            res: crate::cache::fetch(&sc, &t, &progress, &cancel, keep),
        });
        self.fetch_wave(&track);
    }

    fn fetch_wave(&mut self, track: &Track) {
        self.wave = None;
        if let Some(url) = track.waveform_json_url() {
            let (sc, id) = (self.sc.clone(), track.id);
            self.spawn(move || Msg::Wave {
                id,
                res: sc.waveform(&url, WAVE_BUCKETS),
            });
        }
    }

    fn check_playable(&mut self, t: &Track) -> bool {
        if t.is_playable() {
            return true;
        }
        let msg = if t.is_drm_only() {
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
        false
    }

    fn queue_is_page(&self) -> bool {
        self.queue.len() == self.page.tracks.len()
            && self.queue.first().map(|t| t.id) == self.page.tracks.first().map(|t| t.id)
    }

    /// Büyük oynat düğmesi: sayfa çalıyorsa duraklat, değilse baştan (karıştırma açıksa rastgele) çal.
    fn play_page_all(&mut self) {
        if self.queue_is_page() && self.cur.is_some() {
            self.toggle();
            return;
        }
        let playable: Vec<usize> = (0..self.page.tracks.len())
            .filter(|&i| self.page.tracks[i].is_playable())
            .collect();
        if playable.is_empty() {
            return;
        }
        let i = if self.shuffle {
            playable[(self.next_rand() % playable.len() as u64) as usize]
        } else {
            playable[0]
        };
        self.queue = Arc::new(self.page.tracks.clone());
        self.start(i);
    }

    fn play_next_track(&mut self, t: Track) {
        let q = Arc::make_mut(&mut self.queue);
        let at = self.cur.map_or(0, |c| c + 1).min(q.len());
        q.insert(at, t);
        if self.cur.is_none() {
            self.start(at);
        } else {
            self.notify(t!("Sıradaki olarak eklendi", "Will play next"), false);
        }
    }

    fn add_to_queue(&mut self, t: Track) {
        Arc::make_mut(&mut self.queue).push(t);
        if self.cur.is_none() {
            let last = self.queue.len() - 1;
            self.start(last);
        } else {
            self.notify(t!("Sıraya eklendi", "Added to queue"), false);
        }
    }

    fn remove_from_queue(&mut self, i: usize) {
        if Some(i) == self.cur || i >= self.queue.len() {
            return;
        }
        Arc::make_mut(&mut self.queue).remove(i);
        if let Some(c) = self.cur {
            if i < c {
                self.cur = Some(c - 1);
            }
        }
    }

    fn toggle(&mut self) {
        if self.loading {
            return;
        }
        if self.pstat.gen == self.gen && self.pstat.active {
            self.player.toggle();
        } else if let Some(c) = self.cur {
            self.start(c);
        } else if self.page.view == View::Tracks && !self.page.tracks.is_empty() {
            self.play_page_all();
        }
    }

    fn next(&mut self, auto: bool) {
        let Some(c) = self.cur else { return };
        if auto && self.repeat == Repeat::One {
            self.start(c);
            return;
        }
        let playable: Vec<bool> = self.queue.iter().map(Track::is_playable).collect();
        let r = self.next_rand();
        match pick_next(&playable, c, self.shuffle, self.repeat == Repeat::All, r) {
            Some(i) => self.start(i),
            None if auto && self.settings.autoplay => self.request_autoplay(),
            None => {}
        }
    }

    fn request_autoplay(&mut self) {
        let Some(id) = self.current_id() else { return };
        if self.autoplay_pending {
            return;
        }
        self.autoplay_pending = true;
        let (sc, gen) = (self.sc.clone(), self.gen);
        self.spawn(move || Msg::Related {
            gen,
            res: sc.related(id),
        });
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
        self.player.seek(Duration::from_millis(
            (f.clamp(0.0, 1.0) as f64 * dur as f64) as u64,
        ));
    }

    fn apply_volume(&self) {
        let v = if self.muted {
            0.0
        } else {
            self.volume * self.volume
        };
        self.player.set_volume(v);
    }

    fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        self.muted = false;
        self.apply_volume();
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
                            self.page.more = more;
                            if append {
                                self.page.tracks.extend(list);
                            } else {
                                self.page.tracks = list;
                            }
                            if let Some(t) = title {
                                self.page.title = t;
                            }
                        }
                        Err(e) => self.list_error(e),
                    }
                }
                Msg::Entries { seq, append, res } => {
                    if seq != self.search_seq {
                        continue;
                    }
                    self.searching = false;
                    match res {
                        Ok((list, more)) => {
                            self.page.more = more;
                            if append {
                                self.page.entries.extend(list);
                            } else {
                                self.page.entries = list;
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
                                self.notify(tf!("Hoş geldin, {}", "Welcome, {}", me.username), false);
                            }
                            self.login_open = false;
                            self.login_input.clear();
                            self.me = Some(me);
                            self.load_account_data();
                            self.load_library_lists();
                            self.load_likes_preview();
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
                Msg::FollowingIds(res) => match res {
                    Ok(ids) => self.following = ids,
                    Err(e) => self.notify(
                        tf!("Takip listesi okunamadı: {}", "Couldn't load followings: {}", e),
                        true,
                    ),
                },
                Msg::LibPlaylists(res) => {
                    if let Ok(list) = res {
                        self.lib_playlists = list;
                    }
                }
                Msg::LibArtists(res) => {
                    if let Ok(list) = res {
                        self.lib_artists = list;
                    }
                }
                Msg::Related { gen, res } => {
                    self.autoplay_pending = false;
                    if gen != self.gen {
                        continue;
                    }
                    let have: HashSet<u64> = self.queue.iter().map(|t| t.id).collect();
                    let fresh: Vec<Track> = res
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|t| t.is_playable() && !have.contains(&t.id))
                        .collect();
                    if let Some(first) = (!fresh.is_empty()).then(|| self.queue.len()) {
                        Arc::make_mut(&mut self.queue).extend(fresh);
                        self.notify(
                            t!(
                                "Otomatik oynatma: benzer parçalar eklendi",
                                "Autoplay: similar tracks added"
                            ),
                            false,
                        );
                        self.start(first);
                    }
                }
                Msg::Audio { gen, res } => {
                    if gen != self.gen {
                        continue;
                    }
                    self.loading = false;
                    match res {
                        Ok(bytes) => {
                            let dur = self.current().map(|t| Duration::from_millis(t.duration_ms()));
                            self.player.load(gen, bytes, dur);
                            // açılışta geri yüklenen parça: kaldığı saniyeye sar
                            if let Some((id, ms)) = self.resume_pos.take() {
                                if self.current_id() == Some(id) && ms > 3000 {
                                    self.player.seek(Duration::from_millis(ms));
                                }
                            }
                            if let Some(t) = self.current().cloned() {
                                history::push(&mut self.history, t);
                                history::save(&self.history);
                            }
                        }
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
                Msg::LikesPreview(res) => {
                    if let Ok(list) = res {
                        let first_changed =
                            self.likes_preview.first().map(|t| t.id) != list.first().map(|t| t.id);
                        self.likes_preview = list;
                        if first_changed || self.home_related.is_empty() {
                            self.load_home_related();
                        }
                    }
                }
                Msg::Comments { id, append, res } => {
                    if self.page.track.as_ref().map(|t| t.id) == Some(id) {
                        self.page.comments_busy = false;
                        match res {
                            Ok((list, more)) => {
                                if append {
                                    self.page.comments.extend(list);
                                } else {
                                    self.page.comments = list;
                                }
                                self.page.comments_more = more;
                            }
                            Err(e) => self.notify(
                                tf!("Yorumlar yüklenemedi: {}", "Couldn't load comments: {}", e),
                                true,
                            ),
                        }
                    }
                }
                Msg::Profile { id, res } => match res {
                    Ok(p) => {
                        if self.page.user == Some(id) {
                            if !p.username.is_empty() {
                                self.page.title = p.username.clone();
                            }
                            if p.permalink_url.is_some() {
                                self.page.link = p.permalink_url.clone();
                            }
                            if p.avatar_url.is_some() {
                                self.page.art = p.avatar_url.clone();
                            }
                            self.page.profile = Some(Box::new(p));
                        }
                    }
                    Err(e) => self.notify(
                        tf!("Profil yüklenemedi: {}", "Couldn't load the profile: {}", e),
                        true,
                    ),
                },
                Msg::Station { seed, res } => match res {
                    Ok(mut list) => {
                        list.retain(|t| t.id != seed.id && t.is_playable());
                        list.insert(0, seed);
                        self.play_list(list, 0);
                    }
                    Err(e) => self.notify(
                        tf!("İstasyon açılamadı: {}", "Couldn't start the station: {}", e),
                        true,
                    ),
                },
                Msg::Suggest { q, res } => {
                    if q == self.query.trim() {
                        self.suggest = res.unwrap_or_default();
                        self.suggest.retain(|s| s.to_lowercase() != q.to_lowercase());
                        self.suggest_sel = None;
                    }
                }
                Msg::HomeRelated(res) => {
                    if let Ok(list) = res {
                        self.home_related = list;
                    }
                }
                Msg::CardWave { id, res } => {
                    self.wave_inflight = self.wave_inflight.saturating_sub(1);
                    self.wave_pending.remove(&id);
                    if let Ok(w) = res {
                        if self.waves.len() > 300 {
                            self.waves.clear();
                        }
                        self.waves.insert(id, w);
                    }
                }
                Msg::PlayOne(res) => match res {
                    Ok(t) => self.play_list(vec![t], 0),
                    Err(e) => self.notify(tf!("Parça açılamadı: {}", "Couldn't open the track: {}", e), true),
                },
                Msg::LastFmToken(res) => {
                    self.lastfm_busy = false;
                    match res {
                        Ok(token) => {
                            let url = crate::lastfm::auth_url(self.settings.lastfm_key.trim(), &token);
                            self.lastfm_token = Some(token);
                            self.ctx.open_url(egui::OpenUrl::new_tab(url));
                            self.notify(
                                t!(
                                    "Tarayıcıda RustCloud'a izin ver, sonra “Onayladım”a bas",
                                    "Allow RustCloud in the browser, then press “I've allowed it”"
                                ),
                                false,
                            );
                        }
                        Err(e) => self.notify(e, true),
                    }
                }
                Msg::LastFmSession(res) => {
                    self.lastfm_busy = false;
                    match res {
                        Ok((key, user)) => {
                            self.settings.lastfm_session = key;
                            self.settings.lastfm_user = user.clone();
                            self.settings.lastfm_on = true;
                            self.lastfm_token = None;
                            self.save_settings();
                            self.notify(
                                tf!("Last.fm bağlandı: {}", "Connected to Last.fm: {}", user),
                                false,
                            );
                        }
                        Err(e) => self.notify(
                            tf!(
                                "{} (tarayıcıda onayladın mı?)",
                                "{} (did you allow it in the browser?)",
                                e
                            ),
                            true,
                        ),
                    }
                }
                Msg::LastFmScrobble(res) => {
                    if let Err(e) = res {
                        if !self.lastfm_err_shown {
                            self.lastfm_err_shown = true;
                            self.notify(tf!("Last.fm'e işlenemedi: {}", "Couldn't scrobble: {}", e), true);
                        }
                    }
                }
                Msg::UpdateInstalled(res) => {
                    self.update_progress = None;
                    match res {
                        Ok(exe) => {
                            self.update_ready = Some(exe);
                            self.notify(
                                t!(
                                    "Güncelleme hazır; yeniden başlatınca yeni sürüm açılır",
                                    "Update ready; restart to open the new version"
                                ),
                                false,
                            );
                        }
                        Err(e) => {
                            self.notify(
                                tf!(
                                    "Güncellenemedi: {} — sayfa açılıyor",
                                    "Update failed: {} — opening the page",
                                    e
                                ),
                                true,
                            );
                            if let Some((_, page)) = self.update.clone() {
                                self.ctx.open_url(egui::OpenUrl::new_tab(page));
                            }
                        }
                    }
                }
                Msg::Update(res) => {
                    let manual = self.update_checking && self.page.view == View::Settings;
                    self.update_checking = false;
                    match res {
                        Ok((tag, url, asset)) if crate::util::version_newer(&tag, env!("APP_VERSION")) => {
                            self.update = Some((tag, url));
                            self.update_asset = asset;
                        }
                        Ok(_) if manual => {
                            self.notify(t!("RustCloud güncel", "RustCloud is up to date"), false)
                        }
                        Err(e) if manual => self.notify(e, true),
                        _ => {}
                    }
                }
            }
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

    fn poll_player(&mut self) {
        let ctx = self.ctx.clone();
        self.fonts.check(
            &ctx,
            self.page
                .tracks
                .iter()
                .flat_map(|t| [t.title(), t.artist()])
                .chain(
                    self.page
                        .entries
                        .iter()
                        .flat_map(|e| [e.title.as_str(), e.subtitle.as_str()]),
                )
                .chain(self.lib_playlists.iter().map(|e| e.title.as_str()))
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

    /// Arka plandaki devam ettiriciyle durum paylaşımı
    fn sync_continuer(&mut self) {
        let mut adopt = None;
        {
            let mut c = self.cont.shared.lock().unwrap();
            if c.advanced {
                c.advanced = false;
                if c.gen > self.gen {
                    adopt = Some((c.gen, c.cur));
                }
            }
            if let Some((g, cur)) = adopt {
                self.gen = g;
                self.cur = cur;
                self.loading = false;
            }
            c.ui_alive = Instant::now();
            if !Arc::ptr_eq(&c.queue, &self.queue) {
                c.queue = self.queue.clone();
            }
            c.cur = self.cur;
            c.gen = self.gen;
            c.shuffle = self.shuffle;
            c.repeat_all = self.repeat == Repeat::All;
            c.repeat_one = self.repeat == Repeat::One;
            c.stop_after_track = self.sleep == Sleep::EndOfTrack;
            c.skip_next = false;
            c.fade = Duration::from_secs(self.settings.crossfade as u64);
            c.cache_keep = self.settings.cache_tracks as usize;
            // sıra, karıştırma ya da tekrar değiştiyse hazırlanan sıradaki geçersiz
            let sig = (
                Arc::as_ptr(&self.queue) as usize,
                self.shuffle,
                self.repeat.to_u8(),
            );
            let hard = std::mem::take(&mut self.plan_reset);
            if hard || sig != self.plan_sig {
                self.plan_sig = sig;
                // sink'e eklenmiş (boşluksuz) hazırlık geri alınamaz; elle başlatma zaten onu durdurur
                if c.plan.is_some() && (hard || !self.pstat.queued_locked) {
                    c.plan = None;
                    self.player.clear_queued();
                }
            }
        }
        if adopt.is_some() {
            self.resume_dirty = true;
            self.resume_pos = None;
            if let Some(t) = self.current().cloned() {
                self.badge = t.transcoding_badge();
                self.fetch_wave(&t);
                history::push(&mut self.history, t);
                history::save(&self.history);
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

    /// Kapak dokusu ve piksel boyutu (afiş kırpmak için)
    fn art_tex_sized(&mut self, url: &str) -> Option<(TextureId, egui::Vec2)> {
        self.art_tex(url)?;
        match self.art.get(url) {
            Some(ArtSlot::Ready(tex, _, _)) => Some((tex.id(), tex.size_vec2())),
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
            self.art.remove(&key);
        }
    }

    fn art_count(&self) -> usize {
        self.art
            .values()
            .filter(|s| matches!(s, ArtSlot::Ready(..)))
            .count()
    }

    fn clear_art(&mut self) {
        self.art.retain(|_, s| matches!(s, ArtSlot::Loading));
        self.art_queue.clear();
    }

    // ---------- uyku, mini, Discord, klavye ----------

    fn tick_sleep(&mut self) {
        if let Sleep::At(t) = self.sleep {
            if Instant::now() >= t {
                self.sleep = Sleep::Off;
                if self.is_playing() {
                    self.player.pause();
                }
                self.notify(t!("Uyku zamanlayıcısı: durduruldu", "Sleep timer: paused"), false);
            }
        }
    }

    fn set_mini(&mut self, on: bool) {
        if on == self.mini {
            return;
        }
        let ctx = self.ctx.clone();
        if on {
            if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
                self.full_size = r.size();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(320.0, 110.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(420.0, 110.0)));
            if self.settings.mini_on_top {
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            }
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(900.0, 560.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.full_size));
        }
        self.mini = on;
    }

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
            return;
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

    fn keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let typing = ctx.wants_keyboard_input();
        let act = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if act(Modifiers::COMMAND, Key::M) {
            let on = !self.mini;
            self.set_mini(on);
        }
        if act(Modifiers::COMMAND, Key::L) || act(Modifiers::COMMAND, Key::F) {
            self.focus_search = true;
        }
        if act(Modifiers::COMMAND, Key::Comma) {
            self.open_settings();
        }
        if act(Modifiers::ALT, Key::ArrowLeft) {
            self.go_back();
        }
        if act(Modifiers::ALT, Key::ArrowRight) {
            self.go_forward();
        }
        if act(Modifiers::COMMAND, Key::ArrowRight) {
            self.next(false);
        }
        if act(Modifiers::COMMAND, Key::ArrowLeft) {
            self.prev();
        }
        if act(Modifiers::COMMAND, Key::ArrowUp) {
            let v = self.volume + 0.05;
            self.set_volume(v);
        }
        if act(Modifiers::COMMAND, Key::ArrowDown) {
            let v = self.volume - 0.05;
            self.set_volume(v);
        }
        if act(Modifiers::COMMAND, Key::S) {
            self.shuffle = !self.shuffle;
            self.save_settings();
        }
        if act(Modifiers::COMMAND, Key::R) {
            self.repeat = self.repeat.cycle();
            self.save_settings();
        }
        if act(Modifiers::COMMAND, Key::Q) {
            self.queue_open = !self.queue_open;
        }
        if typing {
            return;
        }
        if act(Modifiers::NONE, Key::Space) {
            self.toggle();
        }
        let dur = self.current().map(Track::duration_ms).unwrap_or(0);
        for (key, delta) in [(Key::ArrowRight, 10_000i64), (Key::ArrowLeft, -10_000)] {
            if act(Modifiers::NONE, key) && dur > 0 {
                let target = self.pos_ms() as i64 + delta;
                self.seek_frac(target.max(0) as f32 / dur as f32);
            }
        }
    }

    fn handle_remote(&mut self) {
        for r in self.desktop.poll() {
            match r {
                Remote::Next => self.next(false),
                Remote::Prev => self.prev(),
                Remote::Show => {}
            }
        }
    }

    fn update_viz(&mut self) {
        let bands = self.tap.spectrum(self.viz_bands.len());
        for (v, n) in self.viz_bands.iter_mut().zip(bands) {
            *v = if n > *v { n } else { *v * 0.86 + n * 0.14 };
        }
        self.viz_scope = self.tap.latest(1024);
    }

    fn viz_visible(&self) -> bool {
        self.page.view == View::Visualizer
            || self.mini
            || self.settings.bar_viz != crate::settings::BarViz::Off
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_resume_now();
        self.commit_listen();
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.frame = self.frame.wrapping_add(1);

        // ilk kare: pencere tutamağı hazır → medya tuşları, tepsi
        if self.frame == 1 {
            self.desktop.init(
                frame,
                ctx,
                self.player.clone(),
                self.cont.shared.clone(),
                self.settings.media_keys,
            );
            if self.start_hidden && self.desktop.has_tray() {
                self.desktop.hide_window();
            }
        }
        // sistem teması değişince uygula
        let sys_dark = ctx.input(|i| i.raw.system_theme).map(|t| t == egui::Theme::Dark);
        if sys_dark != self.system_dark {
            self.system_dark = sys_dark;
            if self.settings.theme == ThemePref::System {
                self.apply_theme();
            }
        }

        self.drain();
        self.sync_continuer();
        self.poll_player();
        self.handle_remote();
        self.keys(ctx);
        self.tick_sleep();
        if self.notice.as_ref().is_some_and(|n| n.2.elapsed() > NOTICE_TTL) {
            self.notice = None;
        }
        let viz = self.viz_visible() && self.is_playing();
        if viz {
            self.update_viz();
        }

        if self.mini {
            self.mini_view(ctx);
        } else {
            // panel sırası önemli: alt çubuk → sol kitaplık → sağ sıra → orta
            self.header(ctx);
            self.player_bar(ctx);
            self.central(ctx);
            if self.queue_open {
                self.queue_panel(ctx);
            }
            self.toast(ctx);
            self.login_window(ctx);
            self.shortcuts_window(ctx);
            self.local_dialog_window(ctx);
        }

        // pencere kapatılınca tepside çalmaya devam
        if ctx.input(|i| i.viewport().close_requested())
            && self.settings.keep_playing_on_close
            && self.desktop.has_tray()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.desktop.hide_window();
            self.notify(
                t!(
                    "RustCloud tepside çalmaya devam ediyor",
                    "RustCloud keeps playing in the tray"
                ),
                false,
            );
        }

        // tarayıcıda beğen/takip ettikten sonra pencereye dönünce durumları tazele
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.was_focused && self.refresh_on_focus {
            self.refresh_on_focus = false;
            self.load_account_data();
        }
        self.was_focused = focused;

        self.pump_art();
        self.pump_waves();
        self.pump_suggest();
        self.tick_resume();
        self.tick_listen();
        self.sync_discord();
        let (cur, playing, pos) = (self.current().cloned(), self.is_playing(), self.pos_ms());
        self.desktop.update_media(cur.as_ref(), playing, pos);

        if viz {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.loading
            || self.searching
            || self.login_busy
            || self.art_inflight > 0
            || !self.art_queue.is_empty()
            || self.wave_inflight > 0
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if self.is_playing() {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else if self.notice.is_some() || matches!(self.sleep, Sleep::At(_)) {
            ctx.request_repaint_after(Duration::from_secs(1));
        } else {
            // arka planda devam ettirici ile senkron kalmak için seyrek uyanış
            ctx.request_repaint_after(Duration::from_secs(2));
        }
    }
}

// ---------- serbest yardımcılar ----------

fn entry_id(e: &Entry) -> u64 {
    match e.kind {
        EntryKind::Playlist(id) | EntryKind::User(id) => id,
    }
}

fn search_page(sc: &Sc, q: String, offset: u32) -> Res<(Vec<Track>, Option<More>)> {
    sc.search(&q, offset).map(|list| {
        let more = (!list.is_empty()).then(|| More::Search {
            q: q.clone(),
            offset: offset + PAGE,
        });
        (list, more)
    })
}

fn lib_msg(seq: u64, append: bool, lib: Library, res: Res<LibPage>) -> Msg {
    match res {
        Ok(LibPage::Tracks(t, next)) => Msg::Tracks {
            seq,
            append,
            title: None,
            res: Ok((t, next.map(More::Href))),
        },
        Ok(LibPage::Entries(e, next)) => Msg::Entries {
            seq,
            append,
            res: Ok((e, next.map(|h| More::LibHref(lib, h)))),
        },
        Err(e) => Msg::Tracks {
            seq,
            append,
            title: None,
            res: Err(e),
        },
    }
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
    Some((
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw()),
        tint,
    ))
}
