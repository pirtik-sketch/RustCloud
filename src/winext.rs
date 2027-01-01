//! Rust, winext.rs, Windows'a özgü küçük eklentiler — her yerden çalışan kısayollar (RegisterHotKey), başlık çubuğunu
//! temaya boyama (DWM, Windows 11) ve müzik çalarken ekranı açık tutma. Diğer sistemlerde bunlar boş işlevlerdir.

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum HotKey {
    Toggle,
    Next,
    Prev,
    VolumeUp,
    VolumeDown,
    AddToList,
    Like,
    Output,
    /// küçük arama kutusu
    Find,
    /// bu çalan ne
    Hear,
}

/// Kısayola basıldığı anda ön planda hangi pencere vardı, bizimki ne hâldeydi
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Was {
    pub window: isize,
    /// tepsideydi
    pub hidden: bool,
    pub minimized: bool,
}

/// (tuş, işlev); başına seçilen tuş takımı gelir
#[cfg_attr(not(windows), allow(dead_code))]
const HOTKEYS: [(&str, HotKey); 10] = [
    ("Space", HotKey::Toggle),
    ("→", HotKey::Next),
    ("←", HotKey::Prev),
    ("↑", HotKey::VolumeUp),
    ("↓", HotKey::VolumeDown),
    ("D", HotKey::AddToList),
    ("B", HotKey::Like),
    ("O", HotKey::Output),
    ("F", HotKey::Find),
    ("S", HotKey::Hear),
];

/// Seçilebilen tuş takımları; Ctrl+Alt+ok bazı eski ekran kartlarında görüntüyü döndürür
pub const HOTKEY_BASES: [&str; 3] = ["Ctrl + Alt", "Alt + Shift", "Ctrl + Alt + Shift"];

/// "Ctrl + Alt + Space" gibi tam ad
pub fn hotkey_name(base: usize, key: &str) -> String {
    format!("{} + {key}", HOTKEY_BASES[base.min(HOTKEY_BASES.len() - 1)])
}

pub const SUPPORTED: bool = cfg!(windows);

pub use imp::*;

#[cfg(windows)]
mod imp {
    use super::{HotKey, Was, HOTKEYS};
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use std::sync::Arc;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    };
    use windows_sys::Win32::System::Threading::{
        CancelWaitableTimer, CreateWaitableTimerW, GetCurrentThreadId, SetWaitableTimer,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_DOWN, VK_LEFT,
        VK_RIGHT, VK_SPACE, VK_UP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetMessageW, GetWindowLongPtrW, IsIconic, IsWindowVisible, PostThreadMessageW,
        SetForegroundWindow, SetWindowPos, ShowWindow, GWL_EXSTYLE, MSG, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SW_HIDE, SW_SHOWMINNOACTIVE, WM_HOTKEY, WM_QUIT, WS_EX_TOPMOST,
    };

    fn vk(k: HotKey) -> u32 {
        match k {
            HotKey::Toggle => VK_SPACE as u32,
            HotKey::Next => VK_RIGHT as u32,
            HotKey::Prev => VK_LEFT as u32,
            HotKey::VolumeUp => VK_UP as u32,
            HotKey::VolumeDown => VK_DOWN as u32,
            HotKey::AddToList => 'D' as u32,
            HotKey::Like => 'B' as u32,
            HotKey::Output => 'O' as u32,
            HotKey::Find => 'F' as u32,
            HotKey::Hear => 'S' as u32,
        }
    }

    /// Kısayolları dinleyen thread; bırakılınca kısayollar geri verilir
    pub struct HotKeys {
        thread: Arc<AtomicU32>,
    }

    impl HotKeys {
        /// `on` kendi thread'inden çağrılır (pencere gizliyken de)
        /// `base`: HOTKEY_BASES'teki sıra
        pub fn start(base: usize, on: impl Fn(HotKey) + Send + 'static) -> Option<Self> {
            let base = match base {
                1 => MOD_ALT | MOD_SHIFT,
                2 => MOD_CONTROL | MOD_ALT | MOD_SHIFT,
                _ => MOD_CONTROL | MOD_ALT,
            };
            let thread = Arc::new(AtomicU32::new(0));
            let t2 = thread.clone();
            std::thread::Builder::new()
                .name("hotkeys".into())
                .spawn(move || unsafe {
                    t2.store(GetCurrentThreadId(), Relaxed);
                    let none: HWND = std::ptr::null_mut();
                    for (i, (_, k)) in HOTKEYS.iter().enumerate() {
                        // ses tuşları basılı tutulunca yinelensin
                        let repeat = matches!(k, HotKey::VolumeUp | HotKey::VolumeDown);
                        let mods = base | if repeat { 0 } else { MOD_NOREPEAT };
                        // başka bir uygulama almışsa o kısayol sessizce atlanır
                        RegisterHotKey(none, i as i32 + 1, mods, vk(*k));
                    }
                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, none, 0, 0) > 0 {
                        if msg.message == WM_HOTKEY {
                            if let Some((_, k)) = HOTKEYS.get((msg.wParam as usize).wrapping_sub(1)) {
                                on(*k);
                            }
                        }
                    }
                    for i in 0..HOTKEYS.len() {
                        UnregisterHotKey(none, i as i32 + 1);
                    }
                })
                .ok()?;
            Some(Self { thread })
        }
    }

    impl Drop for HotKeys {
        fn drop(&mut self) {
            let id = self.thread.load(Relaxed);
            if id != 0 {
                unsafe {
                    PostThreadMessageW(id, WM_QUIT, 0, 0);
                }
            }
        }
    }

    /// Pencere başlığını uygulamanın üst çubuğuyla aynı renge boyar (Windows 11; eskilerde etkisiz)
    pub fn paint_title_bar(hwnd: isize, dark: bool, bg: [u8; 3], text: [u8; 3]) {
        const USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const CAPTION_COLOR: u32 = 35;
        const TEXT_COLOR: u32 = 36;
        if hwnd == 0 {
            return;
        }
        let bgr = |c: [u8; 3]| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
        for (attr, v) in [
            (USE_IMMERSIVE_DARK_MODE, u32::from(dark)),
            (CAPTION_COLOR, bgr(bg)),
            (TEXT_COLOR, bgr(text)),
        ] {
            unsafe {
                DwmSetWindowAttribute(
                    hwnd as HWND,
                    attr as _,
                    (&v as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
            }
        }
    }

    /// Pencerenin en çok üstünde durduğu ekranın görev çubuğu dışında kalan alanı, piksel
    pub fn work_area(hwnd: isize) -> Option<[i32; 4]> {
        if hwnd == 0 {
            return None;
        }
        unsafe {
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let m = MonitorFromWindow(hwnd as HWND, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(m, &mut info) == 0 {
                return None;
            }
            let r = info.rcWork;
            Some([r.left, r.top, r.right, r.bottom])
        }
    }

    /// Ekran kapanmasını ve uykuyu engelle/serbest bırak (hep aynı thread'den çağrılmalı)
    /// Windows'un vurgu rengi (0xRRGGBB)
    pub fn system_accent() -> Option<u32> {
        use windows::core::w;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let (mut v, mut n) = (0u32, 4u32);
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\DWM"),
                w!("AccentColor"),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut v as *mut u32).cast()),
                Some(&mut n),
            )
        };
        // 0xAABBGGRR
        r.is_ok()
            .then(|| (v & 0xff) << 16 | (v & 0xff00) | (v >> 16 & 0xff))
    }

    /// Bilgisayarı uykudan uyandıracak zamanlayıcı; bırakılınca iptal olur. Windows'ta "uyandırma
    /// zamanlayıcılarına izin ver" kapalıysa işe yaramaz.
    pub struct WakeTimer(HANDLE);

    impl WakeTimer {
        /// `unix`: uyanılacak an, unix sn
        pub fn at(unix: i64) -> Option<Self> {
            // FILETIME: 1601'den beri 100 ns; artı değer kesin zaman demektir
            let due = (unix + 11_644_473_600) * 10_000_000;
            unsafe {
                let h = CreateWaitableTimerW(std::ptr::null(), 1, std::ptr::null());
                if h.is_null() {
                    return None;
                }
                let t = Self(h);
                (SetWaitableTimer(h, &due, 0, None, std::ptr::null(), 1) != 0).then_some(t)
            }
        }
    }

    impl Drop for WakeTimer {
        fn drop(&mut self) {
            unsafe {
                CancelWaitableTimer(self.0);
                CloseHandle(self.0);
            }
        }
    }

    pub fn was(own: isize) -> Was {
        unsafe {
            let hidden = IsWindowVisible(own as HWND) == 0;
            Was {
                window: GetForegroundWindow() as isize,
                hidden,
                minimized: !hidden && IsIconic(own as HWND) != 0,
            }
        }
    }

    /// Pencereyi gözden sakla; çizilmeye devam eder. Boyu ve yeri değişirken ekranda görünmesin diye.
    pub fn cloak(own: isize, on: bool) {
        const CLOAK: u32 = 13;
        if own == 0 {
            return;
        }
        let v = i32::from(on);
        unsafe {
            DwmSetWindowAttribute(own as HWND, CLOAK as _, (&v as *const i32).cast(), 4);
        }
    }

    /// Hangi açılış ya da kapanış sonuncusuysa onun işi geçerlidir
    static TURN: AtomicU32 = AtomicU32::new(0);

    /// Başka programdayken pencereyi saklı olarak öne getirmeye hazırlan; arayüz küçük kutuyu çizince açar.
    /// Çizemezse de kısa süre sonra kendiliğinden görünür.
    pub fn sneak_in(was: &Was, own: isize) {
        if was.window == own {
            return;
        }
        cloak(own, true);
        let turn = TURN.fetch_add(1, Relaxed) + 1;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            if TURN.load(Relaxed) == turn {
                cloak(own, false);
            }
        });
    }

    /// Küçük kutu kapandı: pencere eski boyuna dönerken saklanır, sonra önceki programın arkasına, görev çubuğuna
    /// ya da tepsiye gider. `back`: klavyeyi önceki programa ver; `top`: pencere hep üstte kalıyor.
    pub fn sneak_out(was: Was, own: isize, back: bool, top: bool) {
        if own == 0 || was.window == own {
            return;
        }
        cloak(own, true);
        let turn = TURN.fetch_add(1, Relaxed) + 1;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(180));
            if TURN.load(Relaxed) != turn {
                return;
            }
            let (own, last) = (own as HWND, was.window as HWND);
            unsafe {
                if was.hidden {
                    ShowWindow(own, SW_HIDE);
                } else if was.minimized {
                    ShowWindow(own, SW_SHOWMINNOACTIVE);
                }
                if back && !last.is_null() {
                    SetForegroundWindow(last);
                }
                let front = if back { last } else { GetForegroundWindow() };
                let over = GetWindowLongPtrW(front, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
                if !top && !was.hidden && !front.is_null() && front != own && !over {
                    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                    SetWindowPos(own, front, 0, 0, 0, 0, flags);
                }
            }
            cloak(own as isize, false);
        });
    }

    /// Bilgisayara en son dokunulduğundan beri geçen süre
    pub fn idle_for() -> Option<std::time::Duration> {
        use windows_sys::Win32::System::SystemInformation::GetTickCount;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        let mut i = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // ikisi de 49 günde bir başa döner: fark yine doğru çıkar
        let ok = unsafe { GetLastInputInfo(&mut i) } != 0;
        ok.then(|| std::time::Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(i.dwTime) as u64))
    }

    pub fn keep_awake(on: bool) {
        unsafe {
            SetThreadExecutionState(if on {
                ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
            } else {
                ES_CONTINUOUS
            });
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{HotKey, Was};

    pub struct HotKeys;

    impl HotKeys {
        pub fn start(_base: usize, _on: impl Fn(HotKey) + Send + 'static) -> Option<Self> {
            None
        }
    }

    pub fn paint_title_bar(_hwnd: isize, _dark: bool, _bg: [u8; 3], _text: [u8; 3]) {}

    pub fn work_area(_hwnd: isize) -> Option<[i32; 4]> {
        None
    }

    pub fn system_accent() -> Option<u32> {
        None
    }

    pub struct WakeTimer;

    impl WakeTimer {
        pub fn at(_unix: i64) -> Option<Self> {
            None
        }
    }

    pub fn keep_awake(_on: bool) {}

    pub fn idle_for() -> Option<std::time::Duration> {
        None
    }

    pub fn was(_own: isize) -> Was {
        Was::default()
    }

    pub fn cloak(_own: isize, _on: bool) {}

    pub fn sneak_out(_was: Was, _own: isize, _back: bool, _top: bool) {}
}
