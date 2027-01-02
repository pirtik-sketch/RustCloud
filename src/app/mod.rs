//! Rust, app/mod.rs, uygulama durumu ve mantığı — sayfalar, gezinme geçmişi, sıra, hesap, arka plan işleri.
//! Arayüz parçaları ve kendi durumu olan özellikler alt modüllerde (personal: beğeni/takip/listeler, quickadd: tek
//! tuşla ekleme, now + lyricsview: şimdi çalan ve sözler, eqpanel, palette, importer, together: birlikte dinleme…).

mod airpanel;
mod autodj;
mod backdrop;
mod calm;
mod card;
mod ducking;
mod earsui;
mod eqpanel;
mod explore;
mod feed;
mod finder;
mod header;
mod home;
mod importer;
mod karaoke;
mod library;
mod listpage;
mod local_dialog;
mod looks;
mod lyricsview;
mod mini;
mod nav;
mod notesui;
mod now;
mod origin;
mod otherview;
mod outputs;
mod ownsound;
mod pages;
mod palette;
mod party;
mod peek;
mod personal;
mod phonelink;
mod phones;
mod pill;
mod playerbar;
mod profile;
mod queue_panel;
mod quickadd;
mod quiz;
mod race;
mod recap;
mod rulesui;
mod scenepage;
mod setmode;
mod settings_page;
mod sharecard;
mod shelf;
mod shuffle;
mod skinview;
mod statspage;
mod story;
mod suggest;
mod swipe;
mod themes_ui;
mod tidy;
mod together;
mod trackpage;
mod tube;
mod tubeshell;
mod versionsview;
mod wakeup;
mod whatsnew;
mod widgets;

use crate::continuer::{Continuer, Edit, Go};
use crate::desktop::{Desktop, Remote};
use crate::discord::{Activity, Discord};
use crate::eq::EqShared;
use crate::fonts::Fonts;
use crate::history;
use crate::i18n;
use crate::local::{self, Artist, LocalList};
use crate::notify::Notifier;
use crate::player::{Clip, Player, Status};
use crate::sc::{
    Comment, Entry, EntryKind, LibPage, Library, Me, Profile, ProfileTab, Res, Sc, Shelf, Track, PAGE,
};
use crate::session;
use crate::settings::{self, Settings, StartPage, ThemePref};
use crate::theme::{self, Behind};
use crate::themes;
use crate::util::{normalize_token, pick_next};
use crate::viz::Tap;
use eframe::egui::{self, Color32, TextureId};
use origin::Origin;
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
/// "Geri al" gibi düğmesi olan bildirim daha uzun kalır
const NOTICE_TTL_ACT: Duration = Duration::from_secs(9);
/// Keşfet kutucukları ve ana sayfadaki türler
pub(crate) const QUICK_TAGS: [&str; 12] = [
    "lofi",
    "phonk",
    "deep house",
    "techno",
    "türkçe rap",
    "ambient",
    "drum and bass",
    "city pop",
    "indie",
    "synthwave",
    "r&b",
    "anadolu rock",
];

/// Listenin devamı nereden gelir
#[derive(Clone)]
enum More {
    Search { q: String, offset: u32 },
    Href(String),
    LibHref(Library, String),
}

enum Msg {
    Tube {
        seq: u64,
        more: bool,
        res: Res<crate::yt::Page>,
    },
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
    /// ana sayfadaki keşfet rafları
    Discover(Res<Vec<Shelf>>),
    /// takip edilenlerin son parçaları (ana sayfa rafı)
    FollowNews(Res<Vec<Track>>),
    /// arka plan için bulanık kapak + kapağın canlı rengi
    Backdrop {
        url: String,
        img: Option<(egui::ColorImage, Option<Color32>)>,
    },
    Lyrics {
        id: u64,
        res: Res<crate::lyrics::Stored>,
    },
    LyricsSearch(Res<Vec<crate::lyrics::Lyrics>>),
    /// kelime kelime zamanlı hali arandı; `of`: hangi sözün
    LyricsWords {
        id: u64,
        of: u64,
        res: Res<crate::lyrics::Stored>,
    },
    /// satırların çevirisi; `of`: hangi sözlerin
    LyricsTranslated {
        id: u64,
        of: u64,
        res: Res<crate::translate::Translated>,
    },
    NowRelated {
        id: u64,
        res: Res<Vec<Track>>,
    },
    /// çalan parçanın yorumları ve (uzun kayıtta) bölümleri
    TrackInfo {
        id: u64,
        list: Option<crate::chapters::Tracklist>,
        by: Option<String>,
        comments: Res<Vec<Comment>>,
    },
    /// yıl özetinin paylaşım resmi
    /// anılar ve rozetler hesaplandı; `listened`: yeni bir dinlemeden sonra
    Story {
        mem: crate::memories::Memories,
        badges: Vec<crate::badges::Badge>,
        heard: HashMap<u64, crate::stats::Heard>,
        listened: bool,
    },
    /// kayıttan çalınacak şarkılar (sıranın adı, şarkılar)
    PlayMany(String, Res<Vec<Track>>),
    /// küçük arama kutusunun sonuçları
    Finder(u64, String, Res<Vec<Track>>),
    /// ayarlardaki deri kartları: dosya, ad, resim
    SkinPics(Vec<(String, String, egui::ColorImage)>),
    /// paylaşım kartı: kapak ve dalga formu, sözler, çizilmiş resim
    ShareParts(u64, Box<sharecard::Parts>),
    ShareLines(u64, Vec<String>),
    ShareCard(u64, Box<egui::ColorImage>),
    /// şarkının diğer hâlleri bulundu
    Versions(u64, Res<Vec<(crate::versions::Kind, Vec<Track>)>>),
    /// listeye yapıştırılan bağlantılardan gelenler, açılamayanların sayısı
    Pasted {
        id: u64,
        list: Vec<Track>,
        bad: usize,
    },
    /// kendini yenileyen listelerin istediği şarkı bilgileri
    RuleTracks(Vec<u64>, Res<Vec<Track>>),
    RecapCard {
        year: i64,
        img: Option<Box<egui::ColorImage>>,
    },
    /// yıl özetindeki parçalar: listeye çevir ya da çal
    RecapTracks {
        year: i64,
        save: bool,
        res: Res<Vec<Track>>,
    },
    /// setteki bir şarkının SoundCloud karşılığı
    ChapterFound {
        id: u64,
        i: usize,
        title: String,
        track: Option<Box<Track>>,
    },
    NowComments {
        id: u64,
        res: Res<(Vec<Comment>, Option<String>)>,
    },
    /// akıllı karıştırma: araya girecek benzer parçalar
    Smart {
        seed: u64,
        res: Res<Vec<Track>>,
    },
    Pinned {
        id: u64,
        res: Res<()>,
    },
    ImportList {
        seq: u64,
        res: Res<(String, Vec<crate::import::Item>)>,
    },
    ImportDone {
        seq: u64,
        found: Vec<crate::import::Match>,
    },
    ListenBrainzUser(Res<String>),
    /// en güzel yeri hazır (bkz. app/peek.rs)
    Peek {
        seq: u64,
        res: Res<Box<crate::highlight::Highlight>>,
    },
    /// bilmecenin bir sorusunun sesi
    Quiz {
        seq: u64,
        round: usize,
        id: u64,
        res: Res<Box<crate::highlight::Highlight>>,
    },
    /// sözü tamamla: hazır soru ve bakılmayan şarkılar
    QuizLine {
        seq: u64,
        round: Option<Box<quiz::Round>>,
        rest: Vec<Track>,
    },
    /// kaydırarak keşfet: bir kartın sesi
    Swipe {
        id: u64,
        res: Res<Box<crate::highlight::Highlight>>,
    },
    SwipeMore(Vec<Vec<Track>>),
    /// listenin altındaki öneriler (birkaç şarkının benzerleri)
    Suggestions {
        list: u64,
        round: u32,
        lists: Vec<Vec<Track>>,
    },
    /// ses başka çıkışa geçti; boş ad = sistem varsayılanı, None = geçecek yer yok
    Output(Option<String>),
    /// bilgisayardaki dosyaların taraması bitti (None: iptal)
    Files(Option<Box<Vec<crate::files::Item>>>),
    /// dışarıdan açılan dosya ya da klasördeki parçalar
    Opened(Vec<String>, Vec<Track>),
    /// seçme penceresinden
    Picked(crate::files::Pick, Result<Vec<std::path::PathBuf>, String>),
    /// çalınamayan parçanın başka yüklemeleri
    Other {
        seq: u64,
        track: Box<Track>,
        why: otherview::Why,
        res: Res<Vec<(f32, Track)>>,
    },
    /// birlikte dinlemede ev sahibinin çaldığı ya da konuğun eklediği parça
    JamTrack {
        seq: u64,
        by: Option<String>,
        res: Res<Track>,
    },
    Audio {
        gen: u64,
        res: Res<Clip>,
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
    /// Last.fm ya da ListenBrainz'e işleme sonucu
    Scrobble(Res<()>),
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
}

/// Sağ alttaki bildirim; istenirse bir-iki düğmeyle
struct Notice {
    msg: String,
    is_err: bool,
    at: Instant,
    actions: Vec<(&'static str, NoticeAct)>,
}

/// Bildirim düğmesinin yaptığı iş
#[derive(Clone)]
enum NoticeAct {
    /// listeye yeni eklenen parçayı geri çıkar
    UndoAdd {
        list: u64,
        track: u64,
    },
    /// listeden çıkarılan parçayı eski yerine koy
    UndoRemove {
        list: u64,
        at: usize,
        track: Box<Track>,
    },
    UndoDeleteList {
        at: usize,
        list: Box<LocalList>,
    },
    /// toplu değişiklikten önceki hâline döndür
    RestoreList(Box<LocalList>),
    UndoLike(Box<Track>),
    UndoBlock(u64),
    UndoQueue(Arc<Vec<Track>>, Option<usize>),
    /// bu parça için liste seçiciyi aç
    Pick(Box<Track>),
    OpenList(u64),
    /// SoundCloud sayfasını tarayıcıda aç
    OpenWeb(Option<String>),
    /// uygulamada çalınamayan parçayı tarayıcıda dinle
    Listen(Option<String>),
    /// silinen temayı geri koy
    RestoreTheme(Box<themes::MyTheme>),
    /// kalınan yerden değil baştan çal
    StartOver,
    /// kulaklık çıkınca duraklatılan müziği sürdür
    Resume,
    OpenFiles,
    /// çalınamayan parçanın başka yüklemelerini göster
    FindOther(Box<Track>),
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
    /// yılın özeti
    Recap,
    /// şarkı bilmece
    Quiz,
    /// oyunlar, anılar ve keşif tek sayfada
    Explore,
    /// kaydırarak keşfet
    Swipe,
    /// anılar ve rozetler
    Story,
    /// odak ve uyku
    Calm,
    /// bu çalan ne
    Ears,
    /// YouTube Music sayfaları (tube.rs)
    Tube,
}

impl View {
    /// Keşfet sekmesinden açılan sayfalar
    fn in_explore(self) -> bool {
        matches!(
            self,
            View::Explore | View::Swipe | View::Quiz | View::Story | View::Calm | View::Ears
        )
    }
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
    Offline,
    /// bilgisayardaki klasörler ve dosyalar
    Files,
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
    /// gösterilme sırası; kendi listende liste de bunu hatırlar
    sort: local::Sort,
    down: bool,
    /// sıralanmışken asıl sıra (kimlikler)
    plain: Vec<u64>,
    entries: Vec<Entry>,
    more: Option<More>,
    link: Option<String>,
    filter: String,
    /// yerel liste sayfasıysa listenin kimliği
    local: Option<u64>,
    /// akış sayfası: SoundCloud akışı yerine uygulamada takip edilenler
    feed_local: bool,
    /// profil sayfası: kişi, sekme, yüklenen bilgi
    user: Option<u64>,
    prof_tab: ProfileTab,
    profile: Option<Box<Profile>>,
    /// parça sayfası: parça, yorumlar (tracks = benzer parçalar)
    track: Option<Box<Track>>,
    comments: Vec<Comment>,
    comments_more: Option<String>,
    comments_busy: bool,
    /// geri dönünce kalınan yer
    scroll: f32,
    /// yüklenirken ayrılındı: dönünce yeniden istenir
    pending: bool,
    /// ayrılırken üstünde "şimdi çalıyor" ekranı açıktı
    under_now: bool,
    /// YouTube Music sayfasıysa yeri ve içeriği
    tube: Option<Box<tube::Tube>>,
}

impl Page {
    /// Sayfanın içeriğini tanıtan imza: çalan sıranın bu sayfadan başlayıp başlamadığını anlamak için
    fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.view as u8, self.lib_tab as u8, self.local, self.user).hash(&mut h);
        (&self.title, &self.link, &self.search_q).hash(&mut h);
        h.finish() | 1
    }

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
            sort: local::Sort::Own,
            down: false,
            plain: Vec::new(),
            entries: Vec::new(),
            more: None,
            link: None,
            filter: String::new(),
            local: None,
            feed_local: false,
            user: None,
            prof_tab: ProfileTab::All,
            profile: None,
            track: None,
            comments: Vec::new(),
            comments_more: None,
            comments_busy: false,
            scroll: 0.0,
            pending: false,
            under_now: false,
            tube: None,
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
    notifier: Notifier,
    desktop: Desktop,

    // gezinme
    page: Page,
    back_stack: Vec<Page>,
    fwd_stack: Vec<Page>,
    /// sayfanın kaydırma yerini bir kez ayarla (yeni sayfa 0, geri gelinen sayfa kaldığı yer)
    scroll_to: Option<f32>,
    /// farenin basılan yan tuşları (geri/ileri)
    side_buttons: Vec<egui::PointerButton>,
    query: String,
    focus_search: bool,
    search_seq: u64,
    /// bu yükleme bitince çalmaya başla (dışarıdan açılan bağlantı)
    play_loaded: Option<u64>,
    /// dışarıdan en son dosya açılışı
    opened_at: Option<Instant>,
    searching: bool,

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
    /// liste → parça üyeliği: "+" düğmesinin ✓ olup olmayacağı
    in_lists: HashSet<u64>,
    picker: Option<quickadd::Picker>,
    drag: Option<quickadd::Drag>,

    // hesap gerektirmeyen beğeni, takip, çevrimdışı parçalar
    likes: Vec<Track>,
    like_ids: HashSet<u64>,
    follows: Vec<Artist>,
    follow_ids: HashSet<u64>,
    /// "bunu önerme" denen parçalar ve sanatçılar (bkz. personal::artist_key)
    blocked: HashSet<u64>,
    offline: Vec<Track>,
    offline_ids: HashSet<u64>,
    offline_mb: Option<u64>,
    pins: personal::Pins,

    // ana sayfa
    discover: Vec<Shelf>,
    follow_news: Vec<Track>,
    home_loaded: Option<Instant>,
    home_busy: usize,
    tube_home: Option<(Instant, Rc<crate::yt::Page>)>,

    /// hazırlanan sıradaki parça geçersiz (sıra/karıştırma değişti ya da elle parça başlatıldı)
    plan_reset: bool,
    plan_sig: (usize, u8, bool),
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
    full_was: pill::Full,
    /// köşe hapı açık (mini de doğrudur)
    pill: Option<pill::Pill>,
    queue_open: bool,
    shortcuts_open: bool,
    start_hidden: bool,
    system_dark: Option<bool>,
    palette: Option<palette::Palette>,
    /// ekolayzer/efekt paneli ve açık sekmesi
    sound: Option<eqpanel::SoundTab>,
    /// panelde kulaklık seçme ekranı açık
    phones_pick: Option<phones::Pick>,
    /// şarkıya özel ses
    own: ownsound::OwnSound,
    /// en güzel yerini dinle
    peeks: peek::Peeks,
    quiz: quiz::Quiz,
    /// seçim, kopyala-yapıştır, sıralama
    tidy: tidy::Tidy,
    /// kendini yenileyen listeler
    ruled: rulesui::Ruled,
    /// şarkının slowed, remix, canlı… hâlleri
    versions: versionsview::Versions,
    /// deri giymiş mini oynatıcı
    deck: skinview::Deck,
    /// paylaşım kartı penceresi; geç gelenleri ayıran sayaç ve sözü istenen açılış
    share: Option<sharecard::ShareCard>,
    share_seq: u64,
    share_asked: Vec<u64>,
    /// başka yerde çalan şarkıyı tanıyan
    ears: crate::ears::Ears,
    /// küçük arama kutusu
    finder: Option<finder::Finder>,
    /// odak turları ve "Kendine zaman"da açık sekme
    focus: crate::focus::Timer,
    calm: calm::CalmTab,
    /// boşta sahnesi
    idle: scenepage::Idle,
    /// uyku zamanlayıcısı müziği ne zaman durdurdu ve ortam sesleri ne zamana kadar sürecek
    air_until: Option<(Instant, Instant)>,
    /// anılar ve rozetler
    story: story::Story,
    /// şarkı notları
    book: notesui::NoteBook,
    /// biri konuşunca müziği kısan dinleyici
    ducker: Option<crate::duck::Ducker>,
    /// telefonlarla bilmece yarışı
    race: race::Race,
    /// kaydırarak keşfet
    swipe: swipe::Swipe,
    /// telefondan kumanda, parti modu, yayın kartı
    phone: phonelink::PhoneLink,
    /// kendi listenin altındaki öneriler
    suggestions: suggest::Suggestions,
    /// çalan sıra nereden başladı
    origin: Option<Origin>,
    importer: Option<importer::Importer>,
    jam: together::Jam,
    hotkeys: Option<crate::winext::HotKeys>,
    awake: bool,

    // şimdi çalan sayfası ve arka plan
    now: now::Now,
    lyr: lyricsview::LyricsView,
    backdrop: backdrop::Backdrop,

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
    /// karıştırmadan önceki sıra (kapatınca geri dönmek için)
    unshuffled: Option<Vec<u64>>,
    /// akıllı karıştırmanın araya koydukları
    mixed_in: HashSet<u64>,
    /// sıranın hangi sayfadan başlatıldığı (Page::key)
    queue_from: u64,
    /// A-B tekrarın bekleyen A noktası, ms
    loop_a: Option<u64>,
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

    notice: Option<Notice>,
    karaoke: Option<karaoke::Karaoke>,
    recap: recap::RecapView,
    party: party::Party,
    files: shelf::ShelfView,
    others: otherview::Others,
    waker: wakeup::Waker,
    whats_new: whatsnew::WhatsNew,
    /// uyku zamanlayıcısı ortam seslerini de susturdu; çalmaya başlayınca kalkar
    air_hush: Option<Instant>,
    /// sesin şu an çıktığı cihaz (ilk çalmaya kadar bilinmez)
    out_device: Option<Arc<str>>,
    /// cihaz bilinmeden önce ekolayzer elle değiştirildi
    eq_touched: bool,
    /// çalan parçanın bölümleri ve akan yorumları
    set: setmode::SetInfo,
    /// uzun kayıtlarda kalınan yerler, en son dinlenen başta
    places: Vec<local::Place>,
    place_saved: Instant,

    /// açık tema düzenleyicisi
    theme_editor: Option<themes_ui::ThemeEditor>,
    /// ayarlardaki "tema kodu yapıştır" kutusu
    theme_code: String,
    rng: u64,
    frame: u64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let first_run = !settings::exists();
        let settings = settings::load();
        let fonts = Fonts::install(&ctx, &settings.font);
        i18n::apply(settings.lang);
        let proxy_err = crate::net::init(&settings.proxy).err();
        ctx.set_zoom_factor(settings.zoom);
        let (tx, rx) = mpsc::channel();
        let eq = EqShared::new(settings.eq);
        let tap = Tap::new();
        let repaint_ctx = ctx.clone();
        let player = Player::new(
            Arc::new(move || repaint_ctx.request_repaint()),
            eq.clone(),
            tap.clone(),
        );
        crate::sounds::init(player.fx(), eq.clone());
        player.set_volume(settings.volume * settings.volume);
        player.set_speed(settings.speed, settings.keep_pitch);
        player.set_reverb(settings.reverb, settings.room);
        player.set_pan8d(if settings.pan8d { settings.pan8d_rate } else { 0.0 });
        player.set_pitch(settings.pitch);
        player.set_vocal_cut(settings.vocal_cut);
        player.set_normalize(settings.normalize);
        player.set_skip_silence(settings.skip_silence);
        if !settings.output_device.is_empty() {
            player.set_device(&settings.output_device);
        }
        let rng = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9)
            | 1;
        let sc = Arc::new(Sc::new());
        let mut desktop = Desktop::new();
        let notifier = Notifier::new(sc.clone(), desktop.click_handler(ctx.clone()));
        let waker = desktop.waker(ctx.clone());
        let focus = crate::focus::Timer::new(player.clone(), notifier.clone());
        let cont = Continuer::new(sc.clone(), player.clone(), notifier.clone(), waker);
        let ears = crate::ears::Ears::new(player.clone(), notifier.clone(), sc.clone());
        {
            let (ears, ctx) = (ears.clone(), ctx.clone());
            desktop.hear = Arc::new(move || {
                let ctx = ctx.clone();
                ears.listen_from_afar(move || ctx.request_repaint());
            });
        }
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
            notifier,
            desktop,
            page: Page::simple(View::Home),
            back_stack: Vec::new(),
            fwd_stack: Vec::new(),
            scroll_to: None,
            side_buttons: Vec::new(),
            query: String::new(),
            focus_search: false,
            search_seq: 0,
            play_loaded: None,
            opened_at: None,
            searching: false,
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
            in_lists: HashSet::new(),
            picker: None,
            drag: None,
            likes: local::load_likes(),
            like_ids: HashSet::new(),
            follows: local::load_follows(),
            follow_ids: HashSet::new(),
            blocked: local::load_blocked(),
            offline: local::load_offline(),
            offline_ids: crate::cache::offline_ids(),
            offline_mb: None,
            pins: personal::Pins::default(),
            discover: Vec::new(),
            follow_news: Vec::new(),
            home_loaded: None,
            home_busy: 0,
            tube_home: None,
            plan_reset: false,
            plan_sig: (0, 0, false),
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
            full_was: pill::Full::default(),
            pill: None,
            queue_open: false,
            shortcuts_open: false,
            start_hidden,
            system_dark: None,
            palette: None,
            sound: None,
            phones_pick: None,
            own: ownsound::OwnSound::default(),
            peeks: peek::Peeks::default(),
            quiz: quiz::Quiz::default(),
            tidy: tidy::Tidy::default(),
            ruled: rulesui::Ruled::default(),
            versions: versionsview::Versions::default(),
            deck: skinview::Deck::default(),
            share: None,
            share_seq: 0,
            share_asked: Vec::new(),
            ears,
            finder: None,
            focus,
            calm: calm::CalmTab::default(),
            idle: scenepage::Idle::default(),
            air_until: None,
            story: story::Story::default(),
            book: notesui::NoteBook::load(),
            ducker: None,
            race: race::Race::default(),
            swipe: swipe::Swipe::default(),
            phone: phonelink::PhoneLink::default(),
            suggestions: suggest::Suggestions::default(),
            origin: None,
            importer: None,
            jam: together::Jam::default(),
            hotkeys: None,
            awake: false,
            now: now::Now::default(),
            lyr: lyricsview::LyricsView::default(),
            backdrop: backdrop::Backdrop::default(),
            queue: Arc::new(Vec::new()),
            cur: None,
            gen: 0,
            loading: false,
            load_progress: Arc::new(AtomicU32::new(0)),
            cancel: Arc::new(AtomicBool::new(false)),
            wave: None,
            badge: String::new(),
            autoplay_pending: false,
            unshuffled: None,
            mixed_in: HashSet::new(),
            queue_from: 0,
            loop_a: None,
            muted: false,
            viz_bands: vec![0.0; 48],
            viz_scope: Vec::new(),
            art: HashMap::new(),
            art_queue: VecDeque::new(),
            art_inflight: 0,
            notice: None,
            karaoke: None,
            recap: recap::RecapView::default(),
            party: party::Party::default(),
            air_hush: None,
            files: shelf::ShelfView::load(),
            others: otherview::Others::load(),
            waker: wakeup::Waker::default(),
            whats_new: whatsnew::WhatsNew::default(),
            out_device: None,
            eq_touched: false,
            set: setmode::SetInfo::default(),
            places: local::load_places(),
            place_saved: Instant::now(),
            theme_editor: None,
            theme_code: String::new(),
            rng,
            frame: 0,
        };
        app.index_personal();
        app.sync_phones();
        app.apply_theme();
        if app.settings.resume {
            app.restore_resume();
        }
        if app.settings.auto_update {
            app.check_update();
        }
        if let Some(token) = stored {
            app.verify_token(token, true);
        }
        app.sync_news();
        app.check_recap();
        app.story_refresh(false);
        app.check_whats_new(first_run);
        if !app.files.shelf.is_empty() {
            app.rescan_files(); // kapalıyken eklenen dosyalar
        }
        app.listen_outside();
        app.refresh_home();
        match app.settings.start_page {
            StartPage::Home if app.settings.tube => app.go_home(),
            StartPage::Home => {}
            StartPage::Feed => app.open_feed(),
            StartPage::Library => app.open_lib_tab(LibTab::Overview),
            StartPage::Likes => app.open_lib_tab(LibTab::Likes),
            StartPage::Lists => app.open_lib_tab(LibTab::Local),
        }
        app.back_stack.clear();
        if let Some(e) = proxy_err {
            app.notify(
                tf!(
                    "Vekil sunucu adresi anlaşılmadı, doğrudan bağlanılıyor: {}",
                    "Couldn't use the proxy address, connecting directly: {}",
                    e
                ),
                true,
            );
        }
        app
    }

    /// Komut satırı kapısını aç; bizi başlatan komutlar pencere gelince yapılır
    fn listen_outside(&self) {
        let (ctx, player, cont) = (self.ctx.clone(), self.player.clone(), self.cont.shared.clone());
        crate::remote::listen(self.desktop.remote_handler(ctx, player, cont));
        let args: Vec<String> = std::env::args().skip(1).collect();
        for c in crate::remote::parse(&args).unwrap_or_default() {
            match c {
                crate::remote::Cmd::Open(what) => self.desktop.later(Remote::Open(what)),
                crate::remote::Cmd::Play => self.desktop.later(Remote::Play),
                crate::remote::Cmd::Find => self.desktop.later(Remote::Find(Default::default())),
                _ => {}
            }
        }
    }

    /// Kapanırken: kalınan yer ve yarım kalan dinleme kaydedilir
    fn farewell(&mut self) {
        self.save_resume_now();
        self.remember_place();
        self.commit_listen();
    }

    // ---------- durum ----------

    fn current(&self) -> Option<&Track> {
        self.cur.and_then(|i| self.queue.get(i))
    }

    fn current_id(&self) -> Option<u64> {
        self.current().map(|t| t.id)
    }

    fn pos_ms(&self) -> u64 {
        // açılışta geri gelen, henüz çalmaya başlamamış parça (başlayınca resume_pos boşalır)
        if let Some((id, ms)) = self.resume_pos {
            if !self.loading && self.current_id() == Some(id) {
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
        self.notice = Some(Notice {
            msg: msg.into(),
            is_err,
            at: Instant::now(),
            actions: Vec::new(),
        });
    }

    /// Düğmeli bildirim ("Geri al" gibi)
    fn notify_with(&mut self, msg: impl Into<String>, actions: Vec<(&'static str, NoticeAct)>) {
        self.notice = Some(Notice {
            msg: msg.into(),
            is_err: false,
            at: Instant::now(),
            actions,
        });
    }

    fn spawn(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    fn save_settings(&mut self) {
        self.settings.volume = self.volume;
        self.settings.shuffle = self.shuffle;
        self.settings.repeat = self.repeat.to_u8();
        let usual = self.usual_sound();
        if let Some(d) = self.out_device.clone().filter(|_| self.settings.eq_per_device) {
            self.settings.keep_eq(&d, usual.eq);
        }
        if self.has_own_sound() {
            // paneldeki ses çalan parçanın; dosyaya her zamanki yazılır
            let mut s = self.settings.clone();
            usual.put(&mut s);
            settings::save(&s);
            crate::sounds::save();
        } else {
            settings::save(&self.settings);
        }
    }

    fn apply_theme(&mut self) {
        let chosen = themes::choose(&self.settings.look, &self.settings.my_themes, self.wants_dark());
        let accent = match self.backdrop.accent() {
            Some(c) if self.settings.accent_art => Some(c),
            _ if self.settings.accent_system => crate::winext::system_accent().map(theme::from_u32),
            _ => Some(self.settings.accent)
                .filter(|a| *a != 0)
                .map(theme::from_u32),
        };
        let behind = if self.settings.ambient && self.backdrop.visible() {
            Behind::Cover
        } else if self.settings.glow {
            Behind::Glow
        } else {
            Behind::Flat
        };
        let pal = theme::build(&chosen, accent, behind);
        theme::set(&self.ctx, pal);
        self.desktop.paint_title_bar(&pal);
    }

    /// Koyu/açık seçimi (sistemi izliyorsa sistemin hali)
    fn wants_dark(&self) -> bool {
        match self.settings.theme {
            ThemePref::Dark => true,
            ThemePref::Light => false,
            ThemePref::System => self.system_dark.unwrap_or(true),
        }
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
    /// `short`: dar üst çubukta
    fn update_label(&self, short: bool) -> Option<String> {
        let (tag, _) = self.update.as_ref()?;
        Some(if self.update_ready.is_some() && short {
            t!("Yeniden başlat", "Restart").to_owned()
        } else if self.update_ready.is_some() {
            tf!("{} hazır · yeniden başlat", "{} ready · restart", tag)
        } else if let Some(p) = &self.update_progress {
            tf!("İndiriliyor %{}", "Downloading {}%", p.load(Relaxed) / 10)
        } else if short {
            t!("Güncelle", "Update").to_owned()
        } else {
            tf!("Yeni sürüm: {} · güncelle", "New version: {} · update", tag)
        })
    }

    fn check_update(&mut self) {
        self.update_checking = true;
        let sc = self.sc.clone();
        self.spawn(move || Msg::Update(sc.latest_release()));
    }

    /// Hız, ton, yankı, 8D ve seviye ayarlarını ses motoruna uygula
    fn apply_fx(&mut self) {
        if !self.tune_own() {
            self.push_sound(&crate::sounds::Sound::of(&self.settings));
            if let Some(k) = &self.karaoke {
                self.player.set_vocal_cut(k.cut); // karaokede vokal kısma ayardan bağımsız
            }
        }
        let s = &self.settings;
        crate::gate::balance(s.balance);
        self.player.set_normalize(s.normalize);
        self.player.set_skip_silence(s.skip_silence);
        self.player.set_pause_unplugged(s.pause_unplugged);
    }

    /// Hazır efekt ayarları: 0 normal, 1 slowed + reverb, 2 nightcore, 3 8D
    fn fx_preset(&mut self, k: u8) {
        let s = &mut self.settings;
        s.pitch = 0.0;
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
                s.vocal_cut = 0.0;
            }
        }
        self.apply_fx();
        self.save_settings();
    }

    /// Şu an hangi hazır ayara denk geliyor
    fn fx_preset_now(&self) -> Option<u8> {
        let s = &self.settings;
        let eq = |a: f32, b: f32| (a - b).abs() < 0.01;
        if s.pitch != 0.0 {
            None
        } else if eq(s.speed, 1.0) && s.reverb == 0.0 && !s.pan8d && s.vocal_cut == 0.0 {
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
        let mut page = Page::simple(View::Feed);
        page.title = t!("Akış", "Feed").to_owned();
        page.feed_local = self.me.is_none();
        if self.page.view == View::Feed {
            self.page = page;
            self.scroll_to = Some(0.0);
        } else {
            self.navigate(page);
        }
        self.load_feed();
    }

    /// Akışı yükle: hesap varsa SoundCloud akışı; yoksa (ya da istenirse) uygulamada takip edilenler
    fn load_feed(&mut self) {
        self.search_seq += 1;
        self.page.tracks.clear();
        self.page.more = None;
        let seq = self.search_seq;
        let sc = self.sc.clone();
        let account = self.me.as_ref().map(|m| m.id).filter(|_| !self.page.feed_local);
        if let Some(me_id) = account {
            self.searching = true;
            self.spawn(move || lib_msg(seq, false, Library::Feed, sc.library(Library::Feed, me_id)));
            return;
        }
        let ids = self.followed_ids();
        self.searching = !ids.is_empty();
        if self.searching {
            self.spawn(move || Msg::Tracks {
                seq,
                append: false,
                title: None,
                res: sc.feed_of(&ids).map(|t| (t, None)),
            });
        }
    }

    /// Uygulamada takip edilen sanatçılar (en yeni takip önce, makul bir sınırla)
    /// Yeni parça denetimine takip edilenleri bildir
    fn sync_news(&self) {
        self.notifier
            .set_news(self.settings.notify_news, self.followed_ids());
    }

    fn followed_ids(&self) -> Vec<u64> {
        // yeni yükleme akışı yalnızca SoundCloud'da var
        let ids = self.follows.iter().map(|a| a.id);
        ids.filter(|id| !crate::yt::is_yt(*id)).take(60).collect()
    }

    /// Kitaplık sekmesi (açık sekmeyse yerinde tazelenir). Hesap yalnızca SoundCloud playlist'leri ve
    /// takipçiler için gerekir; o sekmeler hesapsızken gizlidir.
    fn open_lib_tab(&mut self, tab: LibTab) {
        let logged = self.me.as_ref().map(|m| m.id);
        let tab = if logged.is_none() && library::needs_account(tab) {
            LibTab::Overview
        } else {
            tab
        };
        let mut page = Page::simple(View::Library);
        page.lib_tab = tab;
        if self.page.view == View::Library && self.page.lib_tab == tab {
            self.search_seq += 1;
            self.searching = false;
            self.page = page;
            self.scroll_to = Some(0.0);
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
            LibTab::Offline => {
                self.page.tracks = self.offline.clone();
                return;
            }
            LibTab::Files => {
                self.refresh_files_page();
                return;
            }
            LibTab::Local => return,
            LibTab::Likes => {
                // uygulamadakiler hemen görünür, hesaptakiler ardına eklenir
                self.page.tracks = self.likes.clone();
                Library::Likes
            }
            LibTab::Playlists => Library::Playlists,
            LibTab::Following => {
                self.page.entries = self.follows.iter().map(personal::artist_entry).collect();
                Library::Followings
            }
            LibTab::Followers => Library::Followers,
        };
        let Some(me_id) = logged else { return };
        self.search_seq += 1;
        self.searching = true;
        let seq = self.search_seq;
        let append = matches!(tab, LibTab::Likes | LibTab::Following);
        let sc = self.sc.clone();
        self.spawn(move || lib_msg(seq, append, lib, sc.library(lib, me_id)));
    }

    /// Hesaptan gelen beğeni/takip listesinden uygulamada zaten olanları çıkar
    fn drop_known(&self, tracks: &mut Vec<Track>, entries: &mut Vec<Entry>) {
        if self.page.view != View::Library {
            return;
        }
        match self.page.lib_tab {
            LibTab::Likes => tracks.retain(|t| !self.like_ids.contains(&t.id)),
            LibTab::Following => entries.retain(|e| !self.follow_ids.contains(&entry_id(e))),
            _ => {}
        }
    }

    /// Yeni liste sayfası aç ve içeriğini arka planda yükle.
    fn open_tracks(
        &mut self,
        page: Page,
        job: impl FnOnce(&Sc) -> Res<(Vec<Track>, Option<More>)> + Send + 'static,
    ) {
        self.navigate(page);
        self.load_tracks(job);
    }

    /// Açık sayfanın parça listesini arka planda (yeniden) yükle
    fn load_tracks(&mut self, job: impl FnOnce(&Sc) -> Res<(Vec<Track>, Option<More>)> + Send + 'static) {
        self.search_seq += 1;
        self.searching = true;
        let seq = self.search_seq;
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
        self.close_now();
        if q.contains("soundcloud.com/") {
            self.open_link(q, String::new(), None);
            return;
        }
        let tube = self.settings.tube;
        if let Some(place) = crate::yt::Place::parse(&q).filter(|_| tube) {
            self.query.clear();
            self.open_tube_url(place.url(), String::new(), None);
            return;
        }
        // bir arkadaşın gönderdiği tema kodu
        if self.add_theme_code(&q) {
            self.query.clear();
            return;
        }
        // başka servisin bağlantısı: içe aktarma penceresi (tek şarkıysa da orada bulunur)
        if crate::import::detect(&q).is_some() {
            self.query.clear();
            self.open_importer(q);
            return;
        }
        if tube {
            self.tube_search(q, crate::yt::Kind::All);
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
        self.scroll_to = Some(0.0);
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

    /// Ana sayfa önerilerini (yeniden) yükle: benzerler, takip edilenlerden yeniler, SoundCloud rafları
    fn refresh_home(&mut self) {
        self.home_loaded = Some(Instant::now());
        self.load_home_related();
        let sc = self.sc.clone();
        self.home_busy += 1;
        self.spawn(move || Msg::Discover(sc.discover()));
        let ids = self.followed_ids();
        if !ids.is_empty() {
            let sc = self.sc.clone();
            self.home_busy += 1;
            self.spawn(move || Msg::FollowNews(sc.feed_of(&ids)));
        }
    }

    /// Ana sayfadaki "Sana göre" rafı: son beğenilen ve dinlenenlerden rastgele birine benzeyenler
    fn load_home_related(&mut self) {
        let seeds: Vec<u64> = self
            .likes
            .iter()
            .take(6)
            .chain(self.likes_preview.iter().take(6))
            .chain(self.history.iter().take(8))
            .filter(|t| !self.is_blocked(t) && !t.is_yt())
            .map(|t| t.id)
            .collect();
        if seeds.is_empty() {
            return;
        }
        let id = seeds[(crate::util::next_rand(&mut self.rng) % seeds.len() as u64) as usize];
        let sc = self.sc.clone();
        self.home_busy += 1;
        self.spawn(move || Msg::HomeRelated(sc.related(id)));
    }

    /// Bir rafın/listenin parçalarını sıra yapıp i. parçayı çal
    fn play_list(&mut self, tracks: Vec<Track>, i: usize) {
        let from = self.origin_here();
        self.play_list_from(tracks, i, from);
    }

    fn play_list_from(&mut self, tracks: Vec<Track>, i: usize, from: Option<Origin>) {
        let Some(t) = tracks.get(i).map(|t| self.stand_in(t).clone()) else {
            return;
        };
        if !t.is_playable() && self.settings.auto_other && !self.jam.is_guest() {
            self.play_other(tracks, i);
            return;
        }
        if !self.check_playable(&t) {
            return;
        }
        if self.current_id() == Some(t.id) && !self.loading && self.pstat.gen == self.gen {
            self.toggle();
            return;
        }
        if self.jam_locked() {
            return;
        }
        let first = tracks.first().map(|t| t.id);
        self.queue_from = if first == self.page.tracks.first().map(|t| t.id) {
            self.page.key()
        } else {
            0
        };
        self.origin = from;
        let i = self.set_queue(tracks, i);
        self.start(i);
        self.request_smart();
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
        if let Some(url) = entry.url.clone().filter(|u| crate::yt::is_url(u)) {
            self.open_tube_url(url, entry.title, entry.art_url);
            return;
        }
        if let (EntryKind::Link(_), Some(url)) = (entry.kind, entry.url.clone()) {
            self.open_link(url, entry.title.clone(), entry.art_url.clone());
            return;
        }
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
            EntryKind::Playlist(_) | EntryKind::Link(_) => {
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

    /// soundcloud.com bağlantısını (parça, liste, karışım, profil) liste sayfası olarak aç
    fn open_link(&mut self, url: String, title: String, art: Option<String>) {
        let mut page = Page::simple(View::Tracks);
        let tube = crate::yt::is_url(&url);
        page.label = tube::SERVICES[tube as usize].to_owned();
        page.title = if title.is_empty() { url.clone() } else { title };
        page.link = Some(url.clone());
        page.art = art.map(|u| match tube {
            true => crate::yt::sized(&u, 500),
            false => u.replacen("-t67x67.", "-t500x500.", 1),
        });
        self.navigate(page);
        self.load_link(url);
    }

    /// Açık liste sayfasını bağlantısından doldur
    fn load_link(&mut self, url: String) {
        self.search_seq += 1;
        self.searching = true;
        let seq = self.search_seq;
        let sc = self.sc.clone();
        self.spawn(move || {
            let (title, res) = match sc.resolve(&url) {
                Ok((title, list)) => (Some(title), Ok((list, None))),
                Err(e) => (None, Err(e)),
            };
            Msg::Tracks {
                seq,
                append: false,
                title,
                res,
            }
        });
    }

    /// Bu parçadan başlayan, benzerleriyle süren radyo
    fn start_radio(&mut self, seed: Track) {
        let sc = self.sc.clone();
        let id = seed.id;
        self.notify(
            tf!("“{}” radyosu hazırlanıyor…", "Starting “{}” radio…", seed.title()),
            false,
        );
        self.spawn(move || Msg::Station {
            seed,
            res: sc.related(id),
        });
    }

    /// Parçanın sanatçısının sayfasını uygulama içinde aç
    fn open_artist_of(&mut self, track: &Track) {
        if track.is_file() {
            // dosyada SoundCloud sayfası yok: sanatçı aranır
            self.query = track.scrobble_names().0;
            self.submit_search();
            return;
        }
        if let Some(url) = track.artist_url().filter(|_| track.is_yt()) {
            self.open_tube_url(url, track.artist().to_owned(), None);
            return;
        }
        if track.is_yt() {
            self.tube_search(track.artist().to_owned(), crate::yt::Kind::Artists);
            return;
        }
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
        if !self.is_playing() || self.pstat.peek.is_some() {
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
        let Some(t) = np else { return };
        if let Some(token) = self.listenbrainz_token() {
            let l = listen_of(&t);
            std::thread::spawn(move || {
                let _ = crate::listenbrainz::submit(&token, &l, None);
            });
        }
        if let Some(c) = self.lastfm_creds() {
            let (artist, title) = t.scrobble_names();
            let dur = t.duration_ms() / 1000;
            std::thread::spawn(move || {
                let _ = crate::lastfm::now_playing(&c, &artist, &title, dur);
            });
        }
    }

    fn listenbrainz_token(&self) -> Option<String> {
        let s = &self.settings;
        (s.listenbrainz_on && !s.listenbrainz_user.is_empty() && !s.listenbrainz_token.is_empty())
            .then(|| s.listenbrainz_token.trim().to_owned())
    }

    /// Yapıştırılan ListenBrainz anahtarını doğrula
    fn listenbrainz_connect(&mut self) {
        let token = self.settings.listenbrainz_token.trim().to_owned();
        if token.is_empty() {
            return;
        }
        self.lastfm_busy = true;
        self.spawn(move || Msg::ListenBrainzUser(crate::listenbrainz::validate(&token)));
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
        self.story_refresh(true);
        // iki servis de aynı kuralı kullanır: yarısı ya da 4 dakika
        if !crate::lastfm::should_scrobble(t.duration_ms(), l.ms) {
            return;
        }
        if let Some(token) = self.listenbrainz_token() {
            let (listen, ts) = (listen_of(t), l.started);
            self.spawn(move || Msg::Scrobble(crate::listenbrainz::submit(&token, &listen, Some(ts))));
        }
        if let Some(c) = self.lastfm_creds() {
            let (artist, title) = t.scrobble_names();
            let (ts, dur) = (l.started, t.duration_ms() / 1000);
            self.spawn(move || Msg::Scrobble(crate::lastfm::scrobble(&c, &artist, &title, ts, dur)));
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
        page.track = Some(Box::new(t));
        self.navigate(page);
        self.load_track_page();
    }

    /// Parça sayfasının içeriği: yorumlar ve (sayfanın parça listesine gelen) benzer parçalar
    fn load_track_page(&mut self) {
        let Some(id) = self.page.track.as_ref().map(|t| t.id) else {
            return;
        };
        self.load_tracks(move |sc| sc.related(id).map(|l| (l, None)));
        self.page.comments_busy = true;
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
        self.load_profile_info();
        self.load_profile_tab(ProfileTab::All);
    }

    /// Profilin başlık bandı ve sağ sütunu
    fn load_profile_info(&mut self) {
        let Some(id) = self.page.user else { return };
        let sc = self.sc.clone();
        self.spawn(move || Msg::Profile {
            id,
            res: sc.profile(id),
        });
    }

    /// Açık profilin sekme içeriğini (yeniden) yükle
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
        self.start_radio(seed);
    }

    // ---------- kaldığın yerden devam ----------

    fn restore_resume(&mut self) {
        let r = local::load_resume();
        if r.queue.is_empty() || r.cur >= r.queue.len() {
            return;
        }
        let id = r.queue[r.cur].id;
        self.queue = Arc::new(r.queue);
        self.queue_from = 0;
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
        let (sc, tube) = (self.sc.clone(), self.settings.tube);
        self.spawn(move || {
            let res = if tube { sc.yt.suggest(&q) } else { sc.suggest(&q) };
            Msg::Suggest { q, res }
        });
    }

    // ---------- çalma ----------

    fn start(&mut self, i: usize) {
        let Some(track) = self.queue.get(i).cloned() else {
            return;
        };
        self.drop_peek();
        self.remember_place();
        self.others_moved_on();
        crate::files::know(&track);
        crate::yt::keep(&track);
        if track.is_file() && self.jam.is_host() {
            self.jam_only_here();
        }
        if self.resume_pos.is_some_and(|(id, _)| id != track.id) {
            self.resume_pos = None;
        }
        self.cur = Some(i);
        self.loop_a = None;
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
        let (keep, normalize) = (self.settings.cache_tracks as usize, self.settings.normalize);
        self.spawn(move || Msg::Audio {
            gen,
            res: crate::cache::fetch_clip(&sc, &t, &progress, &cancel, keep, normalize),
        });
        self.fetch_wave(&track);
        self.look_ahead();
    }

    /// YouTube şarkısı indi: gerçek süresi ve dalga formu sesin kendisinden çıkar
    fn tube_loaded(&mut self, clip: &crate::player::Clip) {
        let id = clip.id;
        let Some(c) = self
            .cur
            .filter(|_| crate::yt::is_yt(id) && self.current_id() == Some(id))
        else {
            return;
        };
        if let Some(ms) = clip.dur.map(|d| d.as_millis() as u64) {
            if let Some(t) = Arc::make_mut(&mut self.queue).get_mut(c) {
                t.duration = Some(ms);
            }
        }
        let data = clip.data.clone();
        self.spawn(move || Msg::Wave {
            id,
            res: crate::audio::peaks(&data, WAVE_BUCKETS).ok_or_else(String::new),
        });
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
        if t.is_drm_only() {
            self.notify_with(
                t!(
                    "SoundCloud bu parçayı şifreli yayınlıyor, yalnızca kendi sitesinde çalıyor",
                    "SoundCloud streams this track encrypted; it only plays on their site"
                ),
                vec![
                    (
                        t!("Başka yüklemesini bul", "Find another upload"),
                        NoticeAct::FindOther(Box::new(t.clone())),
                    ),
                    (
                        t!("SoundCloud'da aç", "Open on SoundCloud"),
                        NoticeAct::Listen(t.permalink_url.clone()),
                    ),
                ],
            );
        } else {
            self.notify(
                t!(
                    "Bu parçanın çalınabilir bir formatı yok",
                    "This track has no playable format"
                ),
                true,
            );
        }
        false
    }

    fn queue_is_page(&self) -> bool {
        self.cur.is_some() && self.queue_from == self.page.key()
    }

    /// Büyük oynat düğmesi: sayfa çalıyorsa duraklat, değilse baştan (karıştırma açıksa rastgele) çal.
    fn play_page_all(&mut self) {
        if self.queue_is_page() {
            self.toggle();
            return;
        }
        if self.jam_locked() {
            return;
        }
        let playable: Vec<usize> = (0..self.page.tracks.len())
            .filter(|&i| self.can_play(&self.page.tracks[i]))
            .collect();
        if playable.is_empty() {
            return;
        }
        let i = if self.shuffle {
            playable[(crate::util::next_rand(&mut self.rng) % playable.len() as u64) as usize]
        } else {
            playable[0]
        };
        self.queue_from = self.page.key();
        self.origin = self.origin_here();
        let i = self.set_queue(self.page.tracks.clone(), i);
        self.start(i);
        self.request_smart();
    }

    fn play_next_track(&mut self, t: Track) {
        if self.jam_suggest(&t) {
            return;
        }
        let t = self.stand_in(&t).clone();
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
        if self.jam_suggest(&t) {
            return;
        }
        let t = self.stand_in(&t).clone();
        Arc::make_mut(&mut self.queue).push(t);
        if self.cur.is_none() {
            let last = self.queue.len() - 1;
            self.start(last);
        } else {
            self.notify(t!("Sıraya eklendi", "Added to queue"), false);
        }
    }

    fn add_many_to_queue(&mut self, tracks: Vec<Track>) {
        if tracks.is_empty() || self.jam_locked() {
            return;
        }
        let n = tracks.len();
        let at = self.queue.len();
        let mut tracks = tracks;
        self.swap_in(&mut tracks);
        Arc::make_mut(&mut self.queue).extend(tracks);
        if self.cur.is_none() {
            self.start(at);
        }
        self.notify(
            tf!("{} parça sıraya eklendi", "Added {} tracks to the queue", n),
            false,
        );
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
        if self.pstat.peek.is_some() {
            self.player.toggle(); // önizlemeyi de susturur
            return;
        }
        if self.loading || self.jam_locked() {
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
        // konukken sıradakini ev sahibi seçer (parça bitince de)
        if self.jam.is_guest() {
            if !auto {
                self.jam_locked();
            }
            return;
        }
        if auto && self.repeat == Repeat::One {
            self.start(c);
            return;
        }
        let playable: Vec<bool> = self.queue.iter().map(Track::is_playable).collect();
        match pick_next(&playable, c, self.repeat == Repeat::All) {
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
        if self.jam_locked() {
            return;
        }
        let earlier = (0..c).rev().find(|&i| self.queue[i].is_playable());
        match earlier {
            Some(i) if self.pos_ms() <= 3_000 => self.start(i),
            _ => self.seek_frac(0.0),
        }
    }

    fn seek_frac(&mut self, f: f32) {
        let Some(dur) = self.current().map(Track::duration_ms) else {
            return;
        };
        self.seek_ms((f.clamp(0.0, 1.0) as f64 * dur as f64) as u64);
    }

    fn seek_ms(&mut self, ms: u64) {
        if self.loading || self.jam_locked() {
            return;
        }
        if let Some((_, at)) = &mut self.resume_pos {
            *at = ms; // geri gelen parça henüz çalmıyor: başlayacağı yeri değiştir
            return;
        }
        if self.pstat.gen == self.gen {
            self.player.seek(Duration::from_millis(ms));
        }
    }

    /// Bulunulan yerden ileri/geri sar (ok tuşları, dalga formunda teker)
    fn seek_rel(&mut self, ms: i64) {
        if self.resume_pos.is_some() {
            let dur = self.current().map(Track::duration_ms).unwrap_or(0);
            self.seek_ms(self.pos_ms().saturating_add_signed(ms).min(dur));
        } else if !self.loading && !self.jam_locked() && self.pstat.gen == self.gen {
            self.player.seek_by(ms as f64 / 1000.0);
        }
    }

    fn apply_volume(&self) {
        let v = if self.muted {
            0.0
        } else {
            self.volume * self.volume
        };
        self.player.set_volume(v);
        self.desktop.share_volume(self.volume);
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
                Msg::Tube { seq, more, res } => self.tube_arrived(seq, more, res),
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
                        Ok((mut list, more)) => {
                            self.drop_known(&mut list, &mut Vec::new());
                            list.retain(|t| !self.is_hidden(t));
                            self.page.more = more;
                            if append {
                                self.page.tracks.extend(list);
                            } else {
                                self.page.tracks = list;
                                self.page.plain.clear();
                            }
                            self.sort_page();
                            if let Some(t) = title {
                                self.page.title = t;
                            }
                            if self.play_loaded.take() == Some(seq) {
                                self.play_page_all();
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
                        Ok((mut list, more)) => {
                            self.drop_known(&mut Vec::new(), &mut list);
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
                            // açılış sayfası akışsa artık hesabın akışı gösterilebilir
                            if self.page.view == View::Feed && self.page.tracks.is_empty() {
                                self.page.feed_local = false;
                                self.load_feed();
                            }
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
                    // az önce dinlenenler de tekrar gelmesin
                    let have: HashSet<u64> = self
                        .queue
                        .iter()
                        .chain(self.history.iter().take(20))
                        .map(|t| t.id)
                        .collect();
                    let fresh: Vec<Track> = self
                        .wanted(res.unwrap_or_default())
                        .into_iter()
                        .filter(|t| t.is_playable() && !have.contains(&t.id))
                        .collect();
                    if let Some(first) = (!fresh.is_empty()).then(|| self.queue.len()) {
                        Arc::make_mut(&mut self.queue).extend(fresh);
                        self.origin = Some(Origin::named(t!("Otomatik oynatma", "Autoplay")));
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
                        Ok(clip) => {
                            self.tube_loaded(&clip);
                            self.player.load(gen, clip);
                            // açılışta geri yüklenen ya da belirli bir andan istenen parça
                            match self.resume_pos.take() {
                                Some((id, ms)) if self.current_id() == Some(id) => {
                                    if ms > 3000 {
                                        self.player.seek(Duration::from_millis(ms));
                                    }
                                }
                                _ => self.resume_place(),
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
                        if first_changed && self.likes.is_empty() {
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
                    Ok(list) => {
                        let mut list = self.wanted(list);
                        list.retain(|t| t.id != seed.id && t.is_playable());
                        let n = list.len();
                        let playing = self.current_id() == Some(seed.id) && self.is_playing();
                        let from = Origin::named(tf!("“{}” radyosu", "“{}” radio", seed.title()));
                        list.insert(0, seed);
                        if playing {
                            // zaten çalan parçadan başlatıldıysa baştan alma, yalnızca sırayı değiştir
                            self.swap_queue(list, Some(from));
                            self.cur = Some(0);
                        } else {
                            self.play_list_from(list, 0, Some(from));
                        }
                        self.notify(
                            tf!(
                                "Radyo: {} benzer parça sırada",
                                "Radio: {} similar tracks up next",
                                n
                            ),
                            false,
                        );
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
                    self.home_busy = self.home_busy.saturating_sub(1);
                    if let Ok(list) = res {
                        self.home_related = self.wanted(list);
                    }
                }
                Msg::Discover(res) => {
                    self.home_busy = self.home_busy.saturating_sub(1);
                    // bu raflar isteğe bağlı: gelmezse ana sayfa kalanıyla çalışır
                    if let Ok(list) = res {
                        self.discover = list;
                    }
                }
                Msg::FollowNews(res) => {
                    self.home_busy = self.home_busy.saturating_sub(1);
                    if let Ok(list) = res {
                        self.follow_news = self.wanted(list);
                        if self.was_focused {
                            self.notifier.mark_seen(&self.follow_news);
                        }
                    }
                }
                Msg::Backdrop { url, img } => self.backdrop_ready(url, img),
                Msg::Lyrics { id, res } => self.lyrics_ready(id, res),
                Msg::LyricsSearch(res) => self.lyrics_found(res),
                Msg::LyricsWords { id, of, res } => self.lyrics_words(id, of, res),
                Msg::LyricsTranslated { id, of, res } => self.lyrics_translated(id, of, res),
                Msg::NowRelated { id, res } => {
                    self.now.related = Some((id, lazy(res)));
                }
                Msg::NowComments { id, res } => {
                    self.now.comments = Some((id, lazy(res.map(|r| r.0))));
                }
                Msg::TrackInfo {
                    id,
                    list,
                    by,
                    comments,
                } => self.track_info(id, list, by, comments),
                Msg::ChapterFound { id, i, title, track } => self.chapter_found(id, i, title, track),
                Msg::RecapCard { year, img } => self.recap_card(year, img),
                Msg::Story {
                    mem,
                    badges,
                    heard,
                    listened,
                } => {
                    self.tidy.heard = Rc::new(heard);
                    self.story_ready(mem, badges, listened);
                    self.refresh_rules(None);
                }
                Msg::PlayMany(name, res) => self.play_many(name, res),
                Msg::Versions(id, res) => self.versions_ready(id, res),
                Msg::SkinPics(list) => self.skin_pics(list),
                Msg::ShareParts(seq, parts) => self.share_parts(seq, *parts),
                Msg::ShareLines(seq, lines) => self.share_lines(seq, lines),
                Msg::ShareCard(seq, img) => self.share_drawn(seq, img),
                Msg::Finder(seq, q, res) => self.finder_found(seq, q, res),
                Msg::Pasted { id, list, bad } => self.pasted(id, list, bad),
                Msg::RuleTracks(ids, res) => self.rule_tracks(ids, res),
                Msg::RecapTracks { year, save, res } => self.recap_ready(year, save, res),
                Msg::Smart { seed, res } => {
                    if let Ok(list) = res {
                        self.mix_in(seed, list);
                    }
                }
                Msg::Pinned { id, res } => self.pinned(id, res),
                Msg::ImportList { seq, res } => self.import_listed(seq, res),
                Msg::ImportDone { seq, found } => self.import_found(seq, found),
                Msg::JamTrack { seq, by, res } => self.jam_track(seq, by, res),
                Msg::Files(items) => self.files_ready(items),
                Msg::Picked(what, res) => self.picked(what, res),
                Msg::Opened(what, list) => self.opened(&what, list),
                Msg::Output(to) => self.output_changed(to),
                Msg::QuizLine { seq, round, rest } => self.quiz_line_ready(seq, round, rest),
                Msg::Swipe { id, res } => self.swipe_ready(id, res),
                Msg::SwipeMore(lists) => self.swipe_found(lists),
                Msg::Suggestions { list, round, lists } => self.suggestions_ready(list, round, lists),
                Msg::Peek { seq, res } => self.peek_ready(seq, res),
                Msg::Quiz { seq, round, id, res } => self.quiz_ready(seq, round, id, res),
                Msg::Other { seq, track, why, res } => self.other_found(seq, *track, why, res),
                Msg::ListenBrainzUser(res) => {
                    self.lastfm_busy = false;
                    match res {
                        Ok(name) => {
                            self.notify(
                                tf!("ListenBrainz bağlandı: {}", "Connected to ListenBrainz: {}", name),
                                false,
                            );
                            self.settings.listenbrainz_user = name;
                            self.settings.listenbrainz_on = true;
                        }
                        Err(e) => {
                            self.settings.listenbrainz_user.clear();
                            self.notify(e, true);
                        }
                    }
                    self.save_settings();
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
                    Ok(t) => self.play_list_from(vec![t], 0, None),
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
                Msg::Scrobble(res) => {
                    if let Err(e) = res {
                        if !self.lastfm_err_shown {
                            self.lastfm_err_shown = true;
                            self.notify(
                                tf!("Dinleme gönderilemedi: {}", "Couldn't submit the listen: {}", e),
                                true,
                            );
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
                .chain(self.queue.iter().flat_map(|t| [t.title(), t.artist()]))
                .chain(self.set.texts()),
        );
        self.pstat = self.player.status();
        self.sync_eq_device();
        if let Some(e) = self.player.take_error() {
            self.notify(e, true);
        }
        if self.player.take_unplugged() {
            self.notify_with(
                t!(
                    "Kulaklık çıktı, müziği duraklattım",
                    "Headphones unplugged, music paused"
                ),
                vec![(t!("Devam et", "Resume"), NoticeAct::Resume)],
            );
        }
        if let Some(g) = self.player.take_ended() {
            if g == self.gen && !self.loading {
                if let Some(id) = self.current_id() {
                    self.forget_place(id); // sonuna kadar dinlendi
                }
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
        let mut ended = None;
        let slept;
        let mut rang = None;
        let mut replaced = None;
        let go;
        {
            let mut c = self.cont.shared.lock().unwrap();
            for e in c.edits.drain(..) {
                e.apply(Arc::make_mut(&mut self.queue), &mut self.cur);
                if matches!(e, Edit::Replace(_)) {
                    replaced = Some(t!("Telefon", "Phone"));
                }
            }
            if let Some(since) = c.rang.take() {
                // çalar saati devam ettirici başlattı: sıra onunki
                rang = Some(since);
                replaced = Some(t!("Müzikle uyan", "Wake up to music"));
                self.queue = c.queue.clone();
            }
            if c.advanced {
                c.advanced = false;
                if c.gen > self.gen {
                    adopt = Some((c.gen, c.cur));
                }
            }
            if let Some((g, cur)) = adopt {
                ended = self.cur.and_then(|c| self.queue.get(c)).map(|t| t.id);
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
            c.repeat_all = self.repeat == Repeat::All;
            c.repeat_one = self.repeat == Repeat::One;
            c.stop_after_track = self.sleep == Sleep::EndOfTrack;
            go = std::mem::take(&mut c.go);
            c.locked = self.jam.is_guest();
            c.fade = Duration::from_secs(self.settings.crossfade as u64);
            c.auto_dj = self.settings.auto_dj;
            c.cache_keep = self.settings.cache_tracks as usize;
            c.normalize = self.settings.normalize;
            c.notify = self.settings.notify_track;
            c.new_year = self.settings.new_year;
            c.sleep_at = match self.sleep {
                Sleep::At(t) => Some(t),
                _ => None,
            };
            c.sleep_fade = Duration::from_secs(self.settings.sleep_fade as u64 * 60);
            c.sleep_air = Duration::from_secs(self.settings.sleep_air as u64 * 60);
            slept = std::mem::take(&mut c.slept);
            c.wake = if rang.is_some() { None } else { self.wake_job() };
            // mini oynatıcı ve hap zaten hep görünür: bildirime gerek yok
            c.focused = self.was_focused || self.mini;
            if c.outputs != self.settings.outputs {
                c.outputs = self.settings.outputs.clone();
            }
            // sıra ya da tekrar değiştiyse hazırlanan sıradaki geçersiz; konukken sıradakini ev sahibi belirler
            if self.jam.is_guest() {
                c.stop_after_track = true;
            }
            let sig = (
                Arc::as_ptr(&self.queue) as usize,
                self.repeat.to_u8(),
                self.sleep == Sleep::EndOfTrack,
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
        if let Some(by) = replaced {
            self.queue_replaced(Some(Origin::named(by)));
        }
        if slept {
            self.fell_asleep();
        }
        match rang {
            Some(since) if adopt.is_some() => self.adopt_ring(since),
            // indirme sürerken uyandık ya da hiçbiri açılmadı: baştan biz çalalım
            Some(_) => self.ring(false),
            None => {}
        }
        if adopt.is_some() {
            self.resume_dirty = true;
            self.resume_pos = None;
            self.loop_a = None;
            if let Some(t) = self.current().cloned() {
                self.badge = t.transcoding_badge();
                self.fetch_wave(&t);
                history::push(&mut self.history, t);
                history::save(&self.history);
            }
            if let Some(id) = ended {
                self.forget_place(id);
            }
            if self.sleep == Sleep::EndOfTrack {
                // boşluksuz hazırlanmış parça geri alınamıyordu: başlar başlamaz durdur
                self.sleep = Sleep::Off;
                self.player.pause();
                self.notify(
                    t!(
                        "Uyku zamanlayıcısı: parça bitti, durduruldu",
                        "Sleep timer: track ended, stopped"
                    ),
                    false,
                );
            }
            self.pstat = self.player.status();
            if self.pos_ms() < 10_000 {
                self.resume_place();
            }
        }
        for g in go {
            match g {
                Go::Next => self.next(false),
                Go::Prev => self.prev(),
                Go::Jump { at, id } => {
                    let i = crate::continuer::find(&self.queue, at, id);
                    if let Some(i) = i.filter(|_| !self.jam_locked()) {
                        self.start(i);
                    }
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
                let still = crate::yt::is_still(&url);
                let img = sc.get_bytes(&url).ok().and_then(|b| decode_art(&b, still));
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

    fn clear_art(&mut self) {
        self.art.retain(|_, s| matches!(s, ArtSlot::Loading));
        self.art_queue.clear();
    }

    // ---------- uyku, mini, Discord, klavye ----------

    fn tick_sleep(&mut self) {
        if let Sleep::At(t) = self.sleep {
            if Instant::now() >= t {
                if self.is_playing() {
                    self.player.pause();
                }
                self.fell_asleep();
            }
        }
    }

    /// Uyku zamanlayıcısı müziği durdurdu (pencere gizliyken devam ettirici durdurur)
    fn fell_asleep(&mut self) {
        self.sleep = Sleep::Off;
        let more = Duration::from_secs(self.settings.sleep_air as u64 * 60);
        // pencere uyurken durduysa ortam seslerinin süresi orada işlemeye başlamıştır
        let until = self.cont.shared.lock().unwrap().air_until.take();
        let now = Instant::now();
        let until = until.or_else(|| (!more.is_zero()).then(|| now + more));
        self.air_until = until.map(|t| (now, t));
        if self.air_until.is_none() {
            self.air_hush = Some(Instant::now());
        }
        self.notify(t!("Uyku zamanlayıcısı: durduruldu", "Sleep timer: paused"), false);
    }

    /// Küçük pencere (mini oynatıcı) ile tam pencere arası geçiş; köşe hapı da buradan geçer (pill.rs)
    fn set_mini(&mut self, on: bool) {
        let pill = self.pill.take().is_some();
        if on == self.mini && !pill {
            return;
        }
        self.close_karaoke();
        self.set_fullscreen(false);
        let ctx = self.ctx.clone();
        let send = |c: egui::ViewportCommand| ctx.send_viewport_cmd(c);
        if on && !self.mini {
            let (inner, outer, max) = ctx.input(|i| {
                let v = i.viewport();
                (v.inner_rect, v.outer_rect, v.maximized.unwrap_or(false))
            });
            if let Some(r) = inner.filter(|_| !max) {
                self.full_size = r.size();
            }
            self.full_was = pill::Full {
                at: outer.map(|r| r.min),
                maximized: max,
            };
            if max {
                send(egui::ViewportCommand::Maximized(false));
            }
        }
        if pill {
            send(egui::ViewportCommand::EnableButtons {
                close: true,
                minimized: true,
                maximize: true,
            });
        }
        send(egui::ViewportCommand::MaxInnerSize(egui::Vec2::INFINITY)); // hapın ve derinin sınırı kalksın
        if on {
            self.fit_mini();
            if self.settings.mini_on_top {
                send(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            }
        } else {
            send(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            send(egui::ViewportCommand::MinInnerSize(egui::vec2(900.0, 560.0)));
            send(egui::ViewportCommand::InnerSize(self.full_size));
            if let Some(at) = self.full_was.at.filter(|_| pill && !self.full_was.maximized) {
                send(egui::ViewportCommand::OuterPosition(at));
            }
            if self.full_was.maximized {
                send(egui::ViewportCommand::Maximized(true));
            }
        }
        self.mini = on;
        // başlık çubuğunun rengi çerçeve yeniden gelince kaybolmasın
        self.desktop.paint_title_bar(&theme::p());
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
        if self.loading || self.pstat.peek.is_some() {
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
        // "Sanatçı - Şarkı" diye yüklenenlerde listede yalnızca şarkının adı kalsın
        let (artist, title) = crate::discord::song_name(&track);
        self.discord.set(Some(Activity {
            title,
            artist,
            url: track.permalink_url.clone(),
            art: track.art_url("t500x500"),
            start_ms: (!paused).then_some(start),
            end_ms: (!paused && dur > 0).then_some(start + dur),
            paused_label: paused.then(|| t!("Duraklatıldı", "Paused").to_owned()),
            button_label: match track.is_yt() {
                true => t!("YouTube Music'te dinle", "Listen on YouTube Music"),
                false => t!("SoundCloud'da dinle", "Listen on SoundCloud"),
            }
            .to_owned(),
        }));
    }

    fn keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        const CMD: Modifiers = Modifiers::COMMAND;
        let typing = ctx.wants_keyboard_input();
        let act = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if act(CMD, Key::K) {
            if self.palette.take().is_none() {
                self.open_palette();
            }
        }
        if self.palette.is_some() {
            return; // oklar ve Enter palete ait
        }
        if self.karaoke.is_some() && !typing && act(Modifiers::NONE, Key::Escape) {
            self.close_karaoke();
            return;
        }
        if act(CMD | Modifiers::SHIFT, Key::M) {
            let on = self.pill.is_none();
            self.set_pill(on);
        }
        if act(CMD, Key::M) {
            let on = !self.mini;
            self.set_mini(on);
        }
        // "/" harf olarak gelir: klavyedeki yeri dile göre değişir
        let is_slash = |e: &egui::Event| matches!(e, egui::Event::Text(t) if t == "/");
        let slash = !typing && ctx.input(|i| i.events.iter().any(is_slash));
        if act(CMD, Key::L) || act(CMD, Key::F) || slash {
            self.focus_search = true;
            self.close_now();
        }
        if act(CMD, Key::Comma) {
            self.close_now();
            self.open_settings();
        }
        if act(Modifiers::ALT, Key::ArrowLeft) {
            self.nav_back();
        }
        if act(Modifiers::ALT, Key::ArrowRight) {
            self.nav_forward();
        }
        if act(CMD, Key::ArrowRight) {
            self.next(false);
        }
        if act(CMD, Key::ArrowLeft) {
            self.prev();
        }
        for (k, d) in [(Key::ArrowUp, 0.05), (Key::ArrowDown, -0.05)] {
            if act(CMD, k) {
                let v = self.volume + d;
                self.set_volume(v);
                self.save_settings();
            }
        }
        if act(CMD, Key::S) {
            let on = !self.shuffle;
            self.set_shuffle(on);
        }
        if act(CMD, Key::R) {
            self.repeat = self.repeat.cycle();
            self.save_settings();
        }
        if act(CMD, Key::Q) {
            self.queue_open = !self.queue_open;
        }
        if act(CMD, Key::E) {
            self.toggle_sound(eqpanel::SoundTab::Eq);
        }
        if act(CMD, Key::P) {
            self.toggle_now();
        }
        if act(CMD, Key::T) {
            if self.now.open && self.now.tab == now::NowTab::Lyrics {
                self.close_now();
            } else {
                self.open_now(now::NowTab::Lyrics);
            }
        }
        if act(CMD, Key::B) {
            self.loop_step();
        }
        if act(CMD, Key::O) {
            self.switch_output();
        }
        if act(CMD, Key::D) {
            if let Some(t) = self.current().cloned() {
                self.quick_add(t);
            }
        }
        if act(CMD, Key::H) {
            if let Some(t) = self.current().cloned() {
                self.toggle_like(&t);
            }
        }
        if act(Modifiers::NONE, Key::F5) {
            self.refresh_page();
        }
        if act(Modifiers::NONE, Key::F11) {
            let on = !self.now.fullscreen;
            if on {
                self.show_now();
            }
            self.set_fullscreen(on);
        }
        // Esc önce açık küçük pencereyi kapatır, sonra tam ekranı, en son "şimdi çalıyor"u
        let busy = self.picker.is_some() || self.sound.is_some() || self.queue_open;
        if self.now.open && !busy && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.now.fullscreen {
                self.set_fullscreen(false);
            } else {
                self.close_now();
            }
        }
        if typing || self.quiz_keys(ctx) || self.swipe_keys(ctx) || self.tidy_keys(ctx) {
            return;
        }
        if act(Modifiers::NONE, Key::Space) {
            self.toggle();
        }
        // sette bölüm atla, bölüm yoksa yarım dakika sar
        for (key, forward) in [(Key::ArrowRight, true), (Key::ArrowLeft, false)] {
            if act(Modifiers::SHIFT, key) && !self.chapter_step(forward) {
                self.seek_rel(if forward { 30_000 } else { -30_000 });
            }
        }
        for (key, delta) in [(Key::ArrowRight, 10_000), (Key::ArrowLeft, -10_000)] {
            if act(Modifiers::NONE, key) {
                self.seek_rel(delta);
            }
        }
    }

    fn handle_remote(&mut self) {
        for r in self.desktop.poll() {
            match r {
                // Windows'ta pencereyi istek geldiği anda Win32 getirir (gizliyken buraya gelinmez)
                Remote::Show => {
                    if !cfg!(windows) {
                        self.ctx
                            .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                Remote::Open(what) => self.open_from_outside(what),
                Remote::Find(was) => self.toggle_finder(was),
                Remote::Ears => {
                    self.close_now();
                    self.open_ears();
                }
                Remote::Output(to) => self.output_changed(to),
                Remote::Quit => self.farewell(),
                Remote::Play => {
                    if !self.is_playing() {
                        self.toggle();
                    }
                }
                Remote::Feed => {
                    self.close_now();
                    self.open_feed();
                }
                Remote::ToggleLike(t) => self.toggle_like(&t),
                Remote::Add(t) => self.quick_add(*t),
                Remote::Like(t) => {
                    if !self.is_liked(t.id) {
                        self.toggle_like(&t);
                    }
                }
                // ses thread'e doğrudan uygulandı; arayüzdeki değeri eşitle
                Remote::Volume => {
                    self.volume = self.desktop.shared_volume();
                    self.muted = false;
                    self.save_settings();
                }
            }
        }
    }

    /// Komut satırından ya da "birlikte aç"la gelen bağlantı, dosya ve klasörler hemen çalar
    fn open_from_outside(&mut self, what: Vec<String>) {
        if let Some(link) = what.first().filter(|w| w.starts_with("http")) {
            self.query = link.clone();
            let seq = self.search_seq;
            self.submit_search();
            // bağlantı listesi yüklenince
            self.play_loaded = (self.search_seq != seq).then_some(self.search_seq);
            return;
        }
        if let Some(s) = what
            .first()
            .map(std::path::Path::new)
            .filter(|p| skinview::is_skin(p))
        {
            return self.install_skin(s);
        }
        self.spawn(move || {
            let paths: Vec<_> = what.iter().map(std::path::PathBuf::from).collect();
            Msg::Opened(what, crate::files::open(&paths))
        });
    }

    fn opened(&mut self, what: &[String], mut list: Vec<Track>) {
        let Some(first) = list.first().map(|t| t.id) else {
            let names = what.join(", ");
            self.notify(tf!("Açılamadı: {}", "Couldn't open: {}", names), true);
            return;
        };
        // birden çok dosya seçilip açılınca her biri ayrı ayrı gelir: ilki çalar, gerisi sıraya
        let together = self.opened_at.replace(Instant::now());
        if together.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
            list.retain(|t| !self.queue.iter().any(|q| q.id == t.id));
            self.add_many_to_queue(list);
        } else if self.current_id() != Some(first) || self.pstat.gen != self.gen || self.jam.is_guest() {
            let from = Origin::named(t!("Açılan dosyalar", "Opened files"));
            self.play_list_from(list, 0, Some(from));
        } else if list.len() > 1 {
            // ilk parçası zaten açık olan klasör
            self.origin = Some(Origin::named(t!("Açılan dosyalar", "Opened files")));
            let i = self.set_queue(list, 0);
            self.start(i);
        } else if !self.is_playing() {
            self.toggle();
        }
    }

    /// Her yerden çalışan kısayolları ayara göre aç/kapat
    fn sync_hotkeys(&mut self) {
        if self.settings.hotkeys == self.hotkeys.is_some() {
            return;
        }
        self.hotkeys = if self.settings.hotkeys {
            let f =
                self.desktop
                    .hotkey_handler(self.ctx.clone(), self.player.clone(), self.cont.shared.clone());
            let h = crate::winext::HotKeys::start(self.settings.hotkey_base, f);
            if h.is_none() {
                self.settings.hotkeys = false; // bu sistemde yok
            }
            h
        } else {
            None
        };
    }

    /// Çalarken ekran kapanmasın (ayar açıksa)
    fn sync_awake(&mut self) {
        let want = self.settings.keep_awake && self.is_playing() || self.waker.ringing();
        // kendisi açılan sahne ekranın kapanmasını geciktirmez
        if want != self.awake {
            self.awake = want;
            crate::winext::keep_awake(want);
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
            || (self.mini && self.pill.is_none())
            || self.now.open
            || self.karaoke.is_some()
            || self.sound == Some(eqpanel::SoundTab::Eq)
            || self.settings.bar_viz != crate::settings::BarViz::Off
    }

    /// Yalnızca arka plan müzikle oynuyor: daha seyrek kare yeter, pencere arkadayken (oyunda vb.) durur
    fn backdrop_moves(&self) -> bool {
        self.settings.ambient_motion
            && (self.settings.ambient && self.backdrop.visible() || self.settings.glow)
            && self.was_focused
            && !theme::p().classic
            && self.is_playing()
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.farewell();
        crate::remote::close();
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.take_side_buttons(raw);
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
        self.sync_own_sound();
        self.sync_note();
        self.sync_tidy();
        self.poll_player();
        self.tick_set();
        self.jam_tick();
        self.phone_tick();
        self.handle_remote();
        self.take_dropped(ctx);
        theme::tick(ctx);
        self.arm_peek(ctx);
        self.tick_quiz();
        self.tick_swipe();
        self.keys(ctx);
        self.handle_side_buttons();
        self.tick_sleep();
        self.tick_alarm();
        self.sync_air();
        self.tick_party();
        self.sync_hotkeys();
        self.sync_duck();
        self.sync_focus();
        self.sync_ears();
        self.tick_idle(ctx);
        self.sync_awake();
        self.sync_backdrop();
        // Ctrl +/- ile değişen büyütmeyi hatırla
        let zoom = ctx.zoom_factor();
        if (zoom - self.settings.zoom).abs() > 0.001 {
            self.settings.zoom = zoom;
            self.save_settings();
        }
        let ttl = |n: &Notice| {
            if n.actions.is_empty() {
                NOTICE_TTL
            } else {
                NOTICE_TTL_ACT
            }
        };
        if self.notice.as_ref().is_some_and(|n| n.at.elapsed() > ttl(n)) {
            self.notice = None;
        }
        let party = self.party_on();
        let viz = (self.viz_visible() || party) && self.is_playing();
        let drift = !viz && self.backdrop_moves();
        if viz || drift {
            self.update_viz();
        }

        self.paint_backdrop(ctx, (self.now.open && !self.mini) || self.pill.is_some());
        self.poster_back(ctx);
        if self.finder.is_some() {
            self.finder_view(ctx);
        } else if self.idle.on.is_some() {
            self.scene_view(ctx);
        } else if self.pill.is_some() {
            self.pill_view(ctx);
        } else if self.mini {
            match self.skin_on() {
                true => self.skin_view(ctx),
                false => self.mini_view(ctx),
            }
        } else if self.karaoke.is_some() {
            self.karaoke_view(ctx);
            self.toast(ctx);
            self.palette_window(ctx);
        } else {
            // panel sırası önemli: üst çubuk → alt çubuk → orta
            let tube = self.settings.tube;
            if !self.now.open && !tube {
                self.header(ctx);
            }
            let a = self.now_controls(ctx);
            if a > 0.01 {
                self.player_bar(ctx, a);
            }
            if !self.now.open && tube {
                self.tube_side(ctx);
                self.tube_head(ctx);
            }
            if self.now.open {
                self.now_view(ctx, a);
            } else {
                self.central(ctx);
            }
            if self.queue_open {
                self.queue_panel(ctx);
            }
            self.sound_panel(ctx);
            self.picker_window(ctx);
            self.drag_overlay(ctx);
            self.peek_view(ctx);
            self.note_bubble(ctx);
            self.tidy_bar(ctx);
            self.toast(ctx);
            self.login_window(ctx);
            self.shortcuts_window(ctx);
            self.local_dialog_window(ctx);
            self.note_window(ctx);
            self.rule_window(ctx);
            self.theme_editor_window(ctx);
            self.importer_window(ctx);
            self.other_window(ctx);
            self.versions_window(ctx);
            self.share_window(ctx);
            self.alarm_window(ctx);
            self.whats_new_window(ctx);
            self.own_sounds_window(ctx);
            self.phone_window(ctx);
            self.jam_window(ctx);
            self.palette_window(ctx);
            self.drop_hint(ctx);
            self.badge_pop(ctx);
        }
        self.tick_peek(ctx);
        self.party_view(ctx);
        self.wake_view(ctx);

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
        if focused && !self.was_focused && self.settings.accent_system {
            self.apply_theme(); // Windows'un rengi bu arada değişmiş olabilir
        }
        self.was_focused = focused;

        self.pump_art();
        self.pump_waves();
        self.pump_suggest();
        self.tick_resume();
        self.tick_listen();
        self.sync_discord();
        let (cur, playing, pos) = (self.current().cloned(), self.is_playing(), self.pos_ms());
        self.desktop
            .update_media(cur.as_ref(), playing, pos, self.settings.speed);
        self.desktop.update_taskbar(crate::taskbar::State {
            any: cur.is_some(),
            playing,
            liked: cur.as_ref().is_some_and(|t| self.is_liked(t.id)),
            listed: cur.as_ref().is_some_and(|t| self.in_lists.contains(&t.id)),
        });

        if let Some(pace) = self.party_pace() {
            ctx.request_repaint_after(pace);
        }
        if self.waker.ringing() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if viz || self.backdrop.fading() || self.scene_moves() {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if drift {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else if self.loading
            || self.searching
            || self.login_busy
            || self.art_inflight > 0
            || !self.art_queue.is_empty()
            || self.wave_inflight > 0
            || self.home_busy > 0
            || self.pins.busy > 0
            || self.files.busy()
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
        EntryKind::Playlist(id) | EntryKind::User(id) | EntryKind::Link(id) => id,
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

fn lazy<T>(res: Res<Vec<T>>) -> now::Lazy<T> {
    match res {
        Ok(v) => now::Lazy::Ready(v),
        Err(e) => now::Lazy::Failed(e),
    }
}

/// ListenBrainz'e gidecek bilgi
fn listen_of(t: &Track) -> crate::listenbrainz::Listen {
    let (artist, title) = t.scrobble_names();
    crate::listenbrainz::Listen {
        artist,
        title,
        url: t.permalink_url.clone(),
        duration_ms: t.duration_ms(),
    }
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

/// Geniş resmin ortasındaki kare (RGBA)
fn middle_of(raw: &[u8], w: usize, h: usize) -> Vec<u8> {
    let skip = (w - h) / 2 * 4;
    raw.chunks_exact(w * 4)
        .flat_map(|row| &row[skip..skip + h * 4])
        .copied()
        .collect()
}

/// `middle`: geniş resmin yalnızca ortadaki karesi
fn decode_art(bytes: &[u8], middle: bool) -> Option<(egui::ColorImage, Color32)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let (raw, w) = match middle && w > h {
        true => (middle_of(img.as_raw(), w as usize, h as usize), h),
        false => (img.into_raw(), w),
    };
    let mut sum = [0u64; 3];
    for px in raw.chunks_exact(4) {
        sum[0] += px[0] as u64;
        sum[1] += px[1] as u64;
        sum[2] += px[2] as u64;
    }
    let n = (w as u64 * h as u64).max(1);
    let tint = Color32::from_rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8);
    Some((
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &raw),
        tint,
    ))
}
