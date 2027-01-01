//! Rust, desktop.rs, masaüstü entegrasyonu — medya tuşları (souvlaki: Windows SMTC / Linux MPRIS),
//! Windows tepsi simgesi, pencereyi gizle/göster (Win32), bilgisayarla başlatma

use crate::continuer::{Go, Shared as ContShared};
use crate::notify::Click;
use crate::player::Player;
use crate::remote::Cmd;
use crate::sc::Track;
use crate::settings::Autostart;
use crate::taskbar::{self, Button, Taskbar};
use crate::util::fmt_time;
use crate::winext::{self, HotKey, Was};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Medya penceresindeki zaman çizgisi bu aralıkla tazelenir
const TIMELINE_EVERY: Duration = Duration::from_secs(5);

/// Pencere dışından gelen istekler
#[derive(Debug, Clone)]
pub enum Remote {
    Show,
    /// kısayolla listeye ekle / beğen (basıldığı anda çalan parça)
    Add(Box<Track>),
    Like(Box<Track>),
    /// görev çubuğundaki kalp: beğen ya da beğeniyi kaldır
    ToggleLike(Box<Track>),
    /// yeni parça bildirimine tıklandı: Akış'ı aç
    Feed,
    /// ses düzeyi kısayolla değişti (yeni değer `shared_volume`da)
    Volume,
    /// komut satırından ya da "birlikte aç"la gelen dosyalar, klasörler ya da bağlantı
    Open(Vec<String>),
    /// ses başka çıkışa geçti (bkz. Player::next_output)
    Output(Option<String>),
    /// küçük arama kutusunu aç ya da kapat
    Find(Was),
    /// bulunan şarkıyı göster
    Ears,
    /// açılışta çalmaya başla
    Play,
    /// süreç birazdan kapanıyor: kalınan yeri kaydet
    Quit,
}

pub struct Desktop {
    hwnd: Arc<AtomicIsize>,
    tx: Sender<Remote>,
    rx: Receiver<Remote>,
    controls: Option<souvlaki::MediaControls>,
    #[cfg(windows)]
    _tray: Option<tray_icon::TrayIcon>,
    taskbar: Option<Taskbar>,
    last_meta: Option<u64>,
    last_playing: Option<bool>,
    /// medya penceresine en son bildirilen konum
    last_pos: (Instant, u64),
    /// arayüzdeki ses düzeyi (0..1), kısayol thread'iyle paylaşılır
    volume: Arc<AtomicU32>,
    /// "bu çalan ne": pencere uyurken de çalışır (App kurar)
    pub hear: Arc<dyn Fn() + Send + Sync>,
    initialized: bool,
}

impl Desktop {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            hwnd: Arc::new(AtomicIsize::new(0)),
            tx,
            rx,
            controls: None,
            #[cfg(windows)]
            _tray: None,
            taskbar: None,
            last_meta: None,
            last_playing: None,
            last_pos: (Instant::now(), 0),
            volume: Arc::new(AtomicU32::new(0.8f32.to_bits())),
            hear: Arc::new(|| {}),
            initialized: false,
        }
    }

    pub fn share_volume(&self, v: f32) {
        self.volume.store(v.to_bits(), Ordering::Relaxed);
    }

    /// Ses düzeyinin paylaşılan hali (telefondan kumanda)
    pub fn volume_cell(&self) -> Arc<AtomicU32> {
        self.volume.clone()
    }

    pub fn shared_volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    /// Her yerden çalışan kısayolların yaptığı işler. Pencere tepsideyken arayüz uyuduğu için oynat, ses ve
    /// sonraki doğrudan uygulanır; listeye ekleme o an çalan parçayla birlikte sıraya konur.
    pub fn hotkey_handler(
        &self,
        ctx: eframe::egui::Context,
        player: Player,
        cont: Arc<Mutex<ContShared>>,
    ) -> impl Fn(HotKey) + Send + 'static {
        let (tx, volume) = (self.tx.clone(), self.volume.clone());
        let (hwnd, hear) = (self.hwnd.clone(), self.hear.clone());
        move |k| {
            let playing = || {
                let c = cont.lock().ok()?;
                c.queue.get(c.cur?).cloned().map(Box::new)
            };
            let msg = match k {
                HotKey::Toggle => {
                    player.toggle();
                    None
                }
                HotKey::Next => go(&cont, Go::Next),
                HotKey::Prev => go(&cont, Go::Prev),
                HotKey::VolumeUp | HotKey::VolumeDown => {
                    let d = if k == HotKey::VolumeUp { 0.05 } else { -0.05 };
                    let v = (f32::from_bits(volume.load(Ordering::Relaxed)) + d).clamp(0.0, 1.0);
                    volume.store(v.to_bits(), Ordering::Relaxed);
                    player.set_volume(v * v);
                    Some(Remote::Volume)
                }
                HotKey::AddToList => playing().map(Remote::Add),
                HotKey::Like => playing().map(Remote::Like),
                HotKey::Output => {
                    let pick = cont.lock().map(|c| c.outputs.clone()).unwrap_or_default();
                    Some(Remote::Output(player.next_output(&pick)))
                }
                HotKey::Find => {
                    let h = hwnd.load(Ordering::Relaxed);
                    let was = winext::was(h);
                    #[cfg(windows)]
                    {
                        winext::sneak_in(&was, h);
                        win::show(h, true);
                    }
                    Some(Remote::Find(was))
                }
                HotKey::Hear => {
                    hear();
                    None
                }
            };
            if let Some(m) = msg {
                let _ = tx.send(m);
            }
            ctx.request_repaint();
        }
    }

    /// Komut satırından gelenleri yapan işlev; yazılacak yanıtı döndürür
    pub fn remote_handler(
        &self,
        ctx: eframe::egui::Context,
        player: Player,
        cont: Arc<Mutex<ContShared>>,
    ) -> impl Fn(Cmd) -> String + Send + 'static {
        let key = self.hotkey_handler(ctx.clone(), player.clone(), cont.clone());
        let show = self.waker(ctx.clone());
        let (tx, volume) = (self.tx.clone(), self.volume.clone());
        move |c| {
            let ask = |r: Remote| {
                let _ = tx.send(r);
                ctx.request_repaint();
            };
            let loud = |v: f32| {
                let v = v.clamp(0.0, 1.0);
                volume.store(v.to_bits(), Ordering::Relaxed);
                player.set_volume(v * v);
                ask(Remote::Volume);
                tf!("%{:.0}", "{:.0}%", v * 100.0)
            };
            let active = player.status().active;
            match c {
                Cmd::Toggle if active => key(HotKey::Toggle),
                Cmd::Play if active => player.play(),
                // açılışta geri gelen sıra henüz yüklenmedi: arayüz başlatır
                Cmd::Toggle | Cmd::Play => ask(Remote::Play),
                Cmd::Pause => player.pause(),
                Cmd::Next => key(HotKey::Next),
                Cmd::Prev => key(HotKey::Prev),
                Cmd::Like => key(HotKey::Like),
                Cmd::Add => key(HotKey::AddToList),
                Cmd::Output => key(HotKey::Output),
                Cmd::Hear => key(HotKey::Hear),
                Cmd::Find => {
                    ask(Remote::Show);
                    key(HotKey::Find);
                }
                Cmd::Volume(v) => return loud(v),
                Cmd::VolumeStep(d) => {
                    return loud(f32::from_bits(volume.load(Ordering::Relaxed)) + d);
                }
                Cmd::Show => {
                    show();
                    ask(Remote::Show);
                }
                Cmd::Open(what) => {
                    show();
                    ask(Remote::Show);
                    ask(Remote::Open(what));
                }
                Cmd::Status => return status_text(&player, &cont),
                Cmd::Quit => {
                    ask(Remote::Quit);
                    // yanıt yazılsın, pencere açıksa arayüz kaydetsin
                    std::thread::spawn(|| {
                        std::thread::sleep(Duration::from_millis(400));
                        exit_now();
                    });
                }
            }
            String::new()
        }
    }

    /// Kendi komut satırımızdan gelenler, açılınca yapılmak üzere
    pub fn later(&self, r: Remote) {
        let _ = self.tx.send(r);
    }

    /// Başka iş parçacığından pencereyi getir (çalar saat)
    pub fn waker(&self, ctx: eframe::egui::Context) -> impl Fn() + Send + Sync + 'static {
        let hwnd = self.hwnd.clone();
        move || {
            #[cfg(windows)]
            win::show(hwnd.load(Ordering::Relaxed), true);
            #[cfg(not(windows))]
            let _ = &hwnd;
            ctx.request_repaint();
        }
    }

    pub fn show_window(&self) {
        #[cfg(windows)]
        win::show(self.hwnd.load(Ordering::Relaxed), true);
    }

    /// Bildirime tıklanınca: pencereyi öne getir (tepside gizliyse de)
    pub fn click_handler(&self, ctx: eframe::egui::Context) -> impl Fn(Click) + Send + Sync + 'static {
        let (hwnd, tx) = (self.hwnd.clone(), Mutex::new(self.tx.clone()));
        move |c| {
            #[cfg(windows)]
            win::show(hwnd.load(Ordering::Relaxed), true);
            #[cfg(not(windows))]
            let _ = &hwnd;
            let what = match c {
                Click::Window => Remote::Show,
                Click::Feed => Remote::Feed,
                Click::Ears => Remote::Ears,
            };
            if let Ok(tx) = tx.lock() {
                let _ = tx.send(what);
            }
            ctx.request_repaint();
        }
    }

    /// Görev çubuğu önizlemesindeki düğmeler (Windows)
    fn taskbar_buttons(
        &self,
        ctx: &eframe::egui::Context,
        player: Player,
        cont: Arc<Mutex<ContShared>>,
    ) -> Option<Taskbar> {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        Taskbar::new(self.hwnd.load(Ordering::Relaxed), move |b| {
            let playing = || {
                let c = cont.lock().ok()?;
                c.queue.get(c.cur?).cloned().map(Box::new)
            };
            let msg = match b {
                Button::Toggle => {
                    player.toggle();
                    None
                }
                Button::Next => go(&cont, Go::Next),
                Button::Prev => go(&cont, Go::Prev),
                Button::Like => playing().map(Remote::ToggleLike),
                Button::Add => playing().map(Remote::Add),
            };
            if let Some(m) = msg {
                let _ = tx.send(m);
            }
            ctx.request_repaint();
        })
    }

    pub fn update_taskbar(&mut self, s: taskbar::State) {
        if let Some(t) = &mut self.taskbar {
            t.update(s);
        }
    }

    /// Windows 11: başlık çubuğu uygulamanın üst çubuğuyla aynı renk olsun
    pub fn paint_title_bar(&self, p: &crate::theme::Palette) {
        let rgb = |c: eframe::egui::Color32| [c.r(), c.g(), c.b()];
        // üst çubuk saydam olabilir: zeminin üstündeki hali
        let bg = crate::theme::over(p.bg, p.header);
        crate::winext::paint_title_bar(
            self.hwnd.load(Ordering::Relaxed),
            crate::theme::luma(bg) < 128.0,
            rgb(bg),
            rgb(p.header_text),
        );
    }

    /// İlk karede, pencere oluştuktan sonra çağrılır.
    pub fn init(
        &mut self,
        frame: &eframe::Frame,
        ctx: &eframe::egui::Context,
        player: Player,
        cont: Arc<Mutex<ContShared>>,
        media_keys: bool,
    ) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.hwnd.store(window_handle(frame), Ordering::Relaxed);
        self.paint_title_bar(&crate::theme::p());
        self.taskbar = self.taskbar_buttons(ctx, player.clone(), cont.clone());
        if media_keys {
            self.controls = media_controls(
                self.hwnd.load(Ordering::Relaxed),
                ctx,
                player.clone(),
                cont.clone(),
                self.tx.clone(),
            );
        }
        #[cfg(windows)]
        {
            let key = self.hotkey_handler(ctx.clone(), player.clone(), cont.clone());
            self._tray = tray(ctx, player, self.hwnd.clone(), self.tx.clone(), key);
        }
        #[cfg(not(windows))]
        let _ = (player, cont);
    }

    pub fn poll(&self) -> Vec<Remote> {
        self.rx.try_iter().collect()
    }

    pub fn has_tray(&self) -> bool {
        #[cfg(windows)]
        {
            self._tray.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    /// Medya tuşları penceresindeki bilgileri günceller: parça/durum değişince, sarınca ve çalarken arada bir
    /// (pencerenin kendi zaman çizgisi doğru kalsın).
    pub fn update_media(&mut self, track: Option<&Track>, playing: bool, pos_ms: u64, speed: f32) {
        let tell = || self.tell_system(track, playing, pos_ms, speed);
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(tell)).is_err() {
            // Linux'ta oturum veri yolu koparsa kütüphane panikler (bırakılırken de): medya tuşları susar, müzik sürer
            std::mem::forget(self.controls.take());
        }
    }

    fn tell_system(&mut self, track: Option<&Track>, playing: bool, pos_ms: u64, speed: f32) {
        let Some(c) = self.controls.as_mut() else { return };
        let id = track.map(|t| t.id);
        if id != self.last_meta {
            self.last_meta = id;
            self.last_playing = None;
            if let Some(t) = track {
                let cover = t.art_url("t500x500");
                #[cfg(windows)]
                let cover = cover.or_else(blank_cover);
                let mut show = |cover: Option<&str>| {
                    c.set_metadata(souvlaki::MediaMetadata {
                        title: Some(t.title()),
                        artist: Some(t.artist()),
                        album: None,
                        cover_url: cover,
                        duration: Some(Duration::from_millis(t.duration_ms())),
                    })
                };
                if show(cover.as_deref()).is_err() {
                    let _ = show(None); // kapak açılamadı: ad yine de yazılsın
                }
            }
        }
        let (at, was) = self.last_pos;
        let expect = was
            + if playing {
                (at.elapsed().as_millis() as f32 * speed) as u64
            } else {
                0
            };
        let moved =
            track.is_some() && (pos_ms.abs_diff(expect) > 1200 || (playing && at.elapsed() > TIMELINE_EVERY));
        if self.last_playing != Some(playing) || moved {
            self.last_playing = Some(playing);
            self.last_pos = (Instant::now(), pos_ms);
            let progress = Some(souvlaki::MediaPosition(Duration::from_millis(pos_ms)));
            let _ = c.set_playback(if track.is_none() {
                souvlaki::MediaPlayback::Stopped
            } else if playing {
                souvlaki::MediaPlayback::Playing { progress }
            } else {
                souvlaki::MediaPlayback::Paused { progress }
            });
        }
    }

    /// Pencerenin bulunduğu ekranın görev çubuğu dışındaki alanı: [sol, üst, sağ, alt] piksel (yalnızca Windows)
    pub fn work_area(&self) -> Option<[i32; 4]> {
        crate::winext::work_area(self.hwnd.load(Ordering::Relaxed))
    }

    /// Pencerenin Windows tutamağı (başka sistemde 0)
    pub fn window(&self) -> isize {
        self.hwnd.load(Ordering::Relaxed)
    }

    pub fn hide_window(&self) {
        #[cfg(windows)]
        win::show(self.hwnd.load(Ordering::Relaxed), false);
    }
}

/// Kapaksız dosyada medya penceresinde önceki parçanın kapağı kalmasın diye uygulamanın simgesi
#[cfg(windows)]
fn blank_cover() -> Option<String> {
    let file = crate::cache::dir()?.with_file_name("covers").join("none.png");
    if !file.exists() {
        std::fs::create_dir_all(file.parent()?).ok()?;
        std::fs::write(&file, include_bytes!("../assets/icon-256.png")).ok()?;
    }
    Some(format!("{}{}", crate::files::ART, file.to_string_lossy()))
}

/// Süreci kapat
fn exit_now() -> ! {
    crate::remote::close();
    std::process::exit(0)
}

/// Parça geçme isteği: arayüz uyuyorsa devam ettirici yapar. Arayüze ayrıca ileti gerekmez (None)
fn go(cont: &Mutex<ContShared>, g: Go) -> Option<Remote> {
    if let Ok(mut c) = cont.lock() {
        c.go.push(g);
    }
    None
}

fn status_text(player: &Player, cont: &Mutex<ContShared>) -> String {
    let st = player.status();
    let track = cont.lock().ok().and_then(|c| c.queue.get(c.cur?).cloned());
    let Some(t) = track else {
        return t!("Çalan bir şey yok", "Nothing is playing").to_owned();
    };
    let state = if st.active && !st.paused {
        t!("çalıyor", "playing")
    } else {
        t!("duraklatıldı", "paused")
    };
    format!(
        "{} — {} [{} / {}] {state}",
        t.artist(),
        t.title(),
        fmt_time(st.pos.as_millis() as u64),
        fmt_time(t.duration_ms())
    )
}

fn window_handle(frame: &eframe::Frame) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Masaüstü oturumunun D-Bus'ı var mı (yoksa medya tuşları kütüphanesi çöker)
#[cfg(not(windows))]
fn session_bus() -> bool {
    std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
        || std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|d| std::path::Path::new(&d).join("bus").exists())
}

fn media_controls(
    hwnd: isize,
    ctx: &eframe::egui::Context,
    player: Player,
    cont: Arc<Mutex<ContShared>>,
    tx: Sender<Remote>,
) -> Option<souvlaki::MediaControls> {
    #[cfg(windows)]
    let hwnd = if hwnd == 0 {
        return None;
    } else {
        Some(hwnd as *mut std::ffi::c_void)
    };
    #[cfg(not(windows))]
    let hwnd = {
        let _ = hwnd;
        if !session_bus() {
            return None;
        }
        None
    };
    // ikinci bir RustCloud aynı adı alamaz
    let name = if std::env::args().any(|a| a == "--new") {
        format!("rustcloud.instance{}", std::process::id())
    } else {
        "rustcloud".to_owned()
    };
    let config = souvlaki::PlatformConfig {
        dbus_name: &name,
        display_name: "RustCloud",
        hwnd,
    };
    let mut controls = souvlaki::MediaControls::new(config).ok()?;
    let ctx = ctx.clone();
    let attached = controls.attach(move |event: souvlaki::MediaControlEvent| {
        use souvlaki::MediaControlEvent as E;
        match event {
            // oynat/duraklat doğrudan ses thread'ine gider: pencere gizliyken de çalışır
            E::Toggle => player.toggle(),
            E::Play => player.play(),
            E::Pause => player.pause(),
            E::Next => {
                go(&cont, Go::Next);
            }
            E::Previous => {
                go(&cont, Go::Prev);
            }
            // sistem medya penceresindeki zaman çizgisinden sarma
            E::SetPosition(p) => player.seek(p.0),
            E::Seek(dir) => player.seek_by(signed(dir, 10.0)),
            E::SeekBy(dir, d) => player.seek_by(signed(dir, d.as_secs_f64())),
            E::Raise => {
                let _ = tx.send(Remote::Show);
            }
            _ => {}
        }
        ctx.request_repaint();
    });
    attached.ok()?;
    Some(controls)
}

fn signed(dir: souvlaki::SeekDirection, secs: f64) -> f64 {
    match dir {
        souvlaki::SeekDirection::Forward => secs,
        souvlaki::SeekDirection::Backward => -secs,
    }
}

#[cfg(windows)]
fn tray(
    ctx: &eframe::egui::Context,
    player: Player,
    hwnd: Arc<AtomicIsize>,
    tx: Sender<Remote>,
    key: impl Fn(HotKey) + Send + Sync + 'static,
) -> Option<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let png = include_bytes!("../assets/icon-256.png");
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    let small = image::imageops::resize(&img, 32, 32, image::imageops::FilterType::Triangle);
    let icon = tray_icon::Icon::from_rgba(small.into_raw(), 32, 32).ok()?;

    let show = MenuItem::new(t!("RustCloud'u göster", "Show RustCloud"), true, None);
    let toggle = MenuItem::new(t!("Oynat / Duraklat", "Play / Pause"), true, None);
    let next = MenuItem::new(t!("Sonraki parça", "Next track"), true, None);
    let prev = MenuItem::new(t!("Önceki parça", "Previous track"), true, None);
    let quit = MenuItem::new(t!("Çık", "Quit"), true, None);
    let menu = Menu::new();
    menu.append(&show).ok()?;
    menu.append(&toggle).ok()?;
    menu.append(&next).ok()?;
    menu.append(&prev).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&quit).ok()?;
    let (show_id, toggle_id, quit_id) = (show.id().clone(), toggle.id().clone(), quit.id().clone());
    let (next_id, prev_id) = (next.id().clone(), prev.id().clone());
    let player2 = player.clone();

    // olaylar pencere gizliyken de gelsin diye doğrudan işleyici (arayüz döngüsüne bağlı değil)
    {
        let hwnd = hwnd.clone();
        let tx = tx.clone();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if e.id == show_id {
                win::show(hwnd.load(Ordering::Relaxed), true);
                let _ = tx.send(Remote::Show);
                ctx.request_repaint();
            } else if e.id == toggle_id {
                player.toggle();
            } else if e.id == next_id {
                key(HotKey::Next);
            } else if e.id == prev_id {
                key(HotKey::Prev);
            } else if e.id == quit_id {
                exit_now();
            }
        }));
    }
    {
        let ctx = ctx.clone();
        // sol tık pencereyi getirir, orta tık (teker) çalar/duraklatır
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                ..
            } = e
            else {
                return;
            };
            match button {
                MouseButton::Left => {
                    win::show(hwnd.load(Ordering::Relaxed), true);
                    let _ = tx.send(Remote::Show);
                    ctx.request_repaint();
                }
                MouseButton::Middle => player2.toggle(),
                MouseButton::Right => {}
            }
        }));
    }

    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("RustCloud")
        .with_icon(icon)
        .build()
        .ok()
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW,
    };

    pub fn show(hwnd: isize, visible: bool) {
        if hwnd == 0 {
            return;
        }
        let h = hwnd as windows_sys::Win32::Foundation::HWND;
        unsafe {
            if visible {
                ShowWindow(h, SW_SHOW);
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            } else {
                ShowWindow(h, SW_HIDE);
            }
        }
    }
}

/// Bilgisayarla başlatma: Windows'ta HKCU\...\Run, Linux'ta ~/.config/autostart
pub fn set_autostart(mode: Autostart) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let arg = if mode == Autostart::Tray { " --tray" } else { "" };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let mut cmd = std::process::Command::new("reg");
        cmd.creation_flags(CREATE_NO_WINDOW);
        if mode == Autostart::Off {
            cmd.args(["delete", KEY, "/v", "RustCloud", "/f"]);
            let _ = cmd.status();
            return Ok(());
        }
        let value = format!("\"{}\"{arg}", exe.display());
        let status = cmd
            .args(["add", KEY, "/v", "RustCloud", "/t", "REG_SZ", "/d", &value, "/f"])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("reg add".into())
        }
    }
    #[cfg(not(windows))]
    {
        let dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
            .ok_or("HOME yok")?
            .join("autostart");
        let file = dir.join("rustcloud.desktop");
        if mode == Autostart::Off {
            let _ = std::fs::remove_file(file);
            return Ok(());
        }
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let body = format!(
            "[Desktop Entry]\nType=Application\nName=RustCloud\nExec=\"{}\"{arg}\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(file, body).map_err(|e| e.to_string())
    }
}
