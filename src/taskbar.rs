//! Rust, taskbar.rs, görev çubuğu önizlemesindeki düğmeler (Windows) — beğen, önceki, oynat/duraklat, sonraki, listeye
//! ekle. Tıklamalar pencereye WM_COMMAND olarak gelir; pencere yordamının önüne konan küçük bir ara katman yakalar.
//! Düğme resimleri çalışırken çizilir, dosya gerekmez.

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Button {
    Like,
    Prev,
    Toggle,
    Next,
    Add,
}

/// Düğmelerin görünüşü
#[derive(Clone, Copy, PartialEq, Default, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct State {
    /// çalan (ya da duran) bir parça var
    pub any: bool,
    pub playing: bool,
    pub liked: bool,
    pub listed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
enum Glyph {
    Heart,
    HeartLine,
    Prev,
    Play,
    Pause,
    Next,
    Plus,
    Check,
}

/// Birim karedeki (0..1) nokta şeklin içinde mi
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn inside(g: Glyph, x: f32, y: f32) -> bool {
    let boxed = |x0: f32, y0: f32, x1: f32, y1: f32| x >= x0 && x <= x1 && y >= y0 && y <= y1;
    // tepesi (tip, 0.5), tabanı (base, 0.5 ± h) olan üçgen
    let tri = |base: f32, tip: f32, h: f32| {
        let t = (x - base) / (tip - base);
        (0.0..=1.0).contains(&t) && (y - 0.5).abs() <= h * (1.0 - t)
    };
    let heart = |k: f32| {
        let (u, v) = ((x - 0.5) * k, (0.53 - y) * k);
        let a = u * u + v * v - 1.0;
        a * a * a - u * u * v * v * v <= 0.0
    };
    let seg = |ax: f32, ay: f32, bx: f32, by: f32, w: f32| {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        let (ex, ey) = (x - ax - t * dx, y - ay - t * dy);
        ex * ex + ey * ey <= w * w
    };
    match g {
        Glyph::Heart => heart(3.0),
        Glyph::HeartLine => heart(3.0) && !heart(3.9),
        Glyph::Play => tri(0.26, 0.86, 0.34),
        Glyph::Pause => boxed(0.24, 0.18, 0.42, 0.82) || boxed(0.58, 0.18, 0.76, 0.82),
        Glyph::Prev => boxed(0.18, 0.22, 0.29, 0.78) || tri(0.82, 0.32, 0.28),
        Glyph::Next => boxed(0.71, 0.22, 0.82, 0.78) || tri(0.18, 0.68, 0.28),
        Glyph::Plus => boxed(0.44, 0.16, 0.56, 0.84) || boxed(0.16, 0.44, 0.84, 0.56),
        Glyph::Check => seg(0.18, 0.52, 0.41, 0.74, 0.07) || seg(0.41, 0.74, 0.82, 0.28, 0.07),
    }
}

/// Şeklin `n`×`n` piksel saydamlık haritası, kenarları yumuşatılmış
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn coverage(g: Glyph, n: usize) -> Vec<u8> {
    const SUB: usize = 4;
    let mut out = Vec::with_capacity(n * n);
    for py in 0..n {
        for px in 0..n {
            let mut hits = 0usize;
            for k in 0..SUB * SUB {
                let at = |p: usize, s: usize| (p as f32 + (s as f32 + 0.5) / SUB as f32) / n as f32;
                hits += usize::from(inside(g, at(px, k % SUB), at(py, k / SUB)));
            }
            out.push((hits * 255 / (SUB * SUB)) as u8);
        }
    }
    out
}

pub use imp::Taskbar;

#[cfg(windows)]
mod imp {
    use super::{coverage, Button, Glyph, State};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use windows::core::w;
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, TaskbarList, THBF_DISABLED,
        THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIcon, GetSystemMetrics, RegisterWindowMessageW, HICON, SM_CXSMICON, WM_COMMAND, WM_NCDESTROY,
    };

    const ORDER: [Button; 5] = [
        Button::Like,
        Button::Prev,
        Button::Toggle,
        Button::Next,
        Button::Add,
    ];
    /// Düğme kimlikleri bundan başlar (menü komutlarıyla karışmasın)
    const FIRST_ID: u32 = 0x5C00;
    const SUBCLASS: usize = 0x5C;

    struct Bar {
        hwnd: HWND,
        list: ITaskbarList3,
        state: State,
        /// Explorer düğmeyi oluşturdu ve düğmelerimizi aldı
        added: bool,
        icons: HashMap<Glyph, HICON>,
        light: bool,
        on: Box<dyn Fn(Button)>,
        /// "görev çubuğu düğmesi oluştu" iletisinin numarası
        created: u32,
    }

    thread_local! {
        // pencere yordamı da arayüz de aynı thread'de çalışır
        static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
    }

    /// Görev çubuğu açık renkli mi (düğme resimleri ona göre koyu ya da beyaz)
    fn light_taskbar() -> bool {
        let (mut v, mut n) = (0u32, 4u32);
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("SystemUsesLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut v as *mut u32).cast()),
                Some(&mut n),
            )
        };
        r.is_ok() && v == 1
    }

    fn make_icon(g: Glyph, light: bool) -> HICON {
        let n = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize;
        let ink = if light { 32u8 } else { 255 };
        let bgra: Vec<u8> = coverage(g, n)
            .into_iter()
            .flat_map(|a| [ink, ink, ink, a])
            .collect();
        // 1 bitlik maske satırları 16 bite tamamlanır; alfa kanalı kullanıldığı için hepsi sıfır
        let mask = vec![0u8; n.div_ceil(16) * 2 * n];
        unsafe {
            CreateIcon(
                HINSTANCE(0),
                n as i32,
                n as i32,
                1,
                32,
                mask.as_ptr(),
                bgra.as_ptr(),
            )
        }
        .unwrap_or_default()
    }

    impl Bar {
        fn buttons(&mut self) -> Vec<THUMBBUTTON> {
            let s = self.state;
            ORDER
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let (g, tip) = match b {
                        Button::Like if s.liked => (Glyph::Heart, t!("Beğeniyi kaldır", "Remove like")),
                        Button::Like => (Glyph::HeartLine, t!("Beğen", "Like")),
                        Button::Prev => (Glyph::Prev, t!("Önceki", "Previous")),
                        Button::Toggle if s.playing => (Glyph::Pause, t!("Duraklat", "Pause")),
                        Button::Toggle => (Glyph::Play, t!("Oynat", "Play")),
                        Button::Next => (Glyph::Next, t!("Sonraki", "Next")),
                        Button::Add if s.listed => (Glyph::Check, t!("Listende", "In your playlists")),
                        Button::Add => (Glyph::Plus, t!("Listeme ekle", "Add to my playlist")),
                    };
                    let light = self.light;
                    let icon = *self.icons.entry(g).or_insert_with(|| make_icon(g, light));
                    let mut tb: THUMBBUTTON = unsafe { std::mem::zeroed() };
                    tb.dwMask = THB_ICON | THB_TOOLTIP | THB_FLAGS;
                    tb.iId = FIRST_ID + i as u32;
                    tb.hIcon = icon;
                    for (d, c) in tb.szTip.iter_mut().take(259).zip(tip.encode_utf16()) {
                        *d = c;
                    }
                    tb.dwFlags = if s.any { THBF_ENABLED } else { THBF_DISABLED };
                    tb
                })
                .collect()
        }

        fn add(&mut self) {
            let b = self.buttons();
            self.added = unsafe { self.list.ThumbBarAddButtons(self.hwnd, &b) }.is_ok();
        }
    }

    unsafe extern "system" fn hook(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(hook), SUBCLASS);
            BAR.with(|b| {
                if let Ok(mut b) = b.try_borrow_mut() {
                    *b = None;
                }
            });
        } else if msg == WM_COMMAND && (wp.0 >> 16) as u32 & 0xffff == THBN_CLICKED {
            let i = ((wp.0 & 0xffff) as u32).wrapping_sub(FIRST_ID) as usize;
            if let Some(b) = ORDER.get(i) {
                BAR.with(|bar| {
                    if let Ok(Some(bar)) = bar.try_borrow().as_deref() {
                        (bar.on)(*b);
                    }
                });
                return LRESULT(0);
            }
        } else if msg >= 0xC000 {
            // kayıtlı ileti: pencere ilk görününce, tepsiden dönünce ve Explorer yeniden başlayınca gelir
            BAR.with(|b| {
                if let Ok(mut b) = b.try_borrow_mut() {
                    if let Some(bar) = b.as_mut().filter(|bar| bar.created == msg) {
                        bar.add();
                    }
                }
            });
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }

    pub struct Taskbar(());

    impl Taskbar {
        /// Pencerenin thread'inden çağrılmalı. `on` da o thread'de, pencere iletisi işlenirken çalışır.
        pub fn new(hwnd: isize, on: impl Fn(Button) + 'static) -> Option<Self> {
            if hwnd == 0 {
                return None;
            }
            let hwnd = HWND(hwnd);
            unsafe {
                let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok()?;
                list.HrInit().ok()?;
                let mut bar = Bar {
                    hwnd,
                    list,
                    state: State::default(),
                    added: false,
                    icons: HashMap::new(),
                    light: light_taskbar(),
                    on: Box::new(on),
                    created: RegisterWindowMessageW(w!("TaskbarButtonCreated")),
                };
                // görev çubuğu düğmesi zaten varsa ileti bir daha gelmez: hemen dene
                bar.add();
                BAR.with(|b| *b.borrow_mut() = Some(bar));
                if !SetWindowSubclass(hwnd, Some(hook), SUBCLASS, 0).as_bool() {
                    BAR.with(|b| *b.borrow_mut() = None);
                    return None;
                }
            }
            Some(Self(()))
        }

        pub fn update(&mut self, s: State) {
            BAR.with(|b| {
                let Ok(mut b) = b.try_borrow_mut() else { return };
                let Some(bar) = b.as_mut().filter(|bar| bar.state != s) else {
                    return;
                };
                bar.state = s;
                if bar.added {
                    let list = bar.buttons();
                    let _ = unsafe { bar.list.ThumbBarUpdateButtons(bar.hwnd, &list) };
                }
            });
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Button, State};

    pub struct Taskbar;

    impl Taskbar {
        pub fn new(_hwnd: isize, _on: impl Fn(Button) + 'static) -> Option<Self> {
            None
        }

        pub fn update(&mut self, _s: State) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_are_drawn_and_mirrored() {
        let sum = |g, n| coverage(g, n).iter().map(|v| *v as usize).sum::<usize>();
        for g in [
            Glyph::Heart,
            Glyph::HeartLine,
            Glyph::Prev,
            Glyph::Play,
            Glyph::Pause,
            Glyph::Next,
            Glyph::Plus,
            Glyph::Check,
        ] {
            for n in [16usize, 20, 24, 32] {
                let c = coverage(g, n);
                let full = sum(g, n) as f32 / (n * n * 255) as f32;
                assert!((0.06..0.6).contains(&full), "{g:?} {n} {full}");
                // kenara taşmaz
                let edge = (0..n).all(|k| c[k] == 0 && c[(n - 1) * n + k] == 0 && c[k * n] == 0);
                assert!(edge, "{g:?} {n}");
            }
        }
        assert!(sum(Glyph::HeartLine, 32) < sum(Glyph::Heart, 32));
        let (a, b) = (coverage(Glyph::Prev, 24), coverage(Glyph::Next, 24));
        for y in 0..24 {
            for x in 0..24 {
                assert!((a[y * 24 + x] as i32 - b[y * 24 + 23 - x] as i32).abs() <= 32);
            }
        }
    }
}
