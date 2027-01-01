//! Rust, clip.rs, panoya resim — Windows'ta hem PNG hem DIB olarak konur (Discord, tarayıcılar ve Paint okur), Linux'ta
//! wl-copy ya da xclip kullanılır. Yazıyı egui kopyalar.

use eframe::egui::Color32;

pub fn supported() -> bool {
    imp::supported()
}

/// `owner`: pencere tutamağı; `size`: [en, boy], `px` satır satır
pub fn copy_image(owner: isize, png: &[u8], size: [usize; 2], px: &[Color32]) -> bool {
    imp::copy_image(owner, png, size, px)
}

/// Başlıksız BMP: 32 bit, alttan üste
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn dib(size: [usize; 2], px: &[Color32]) -> Vec<u8> {
    let [w, h] = size;
    let mut v = Vec::with_capacity(40 + w * h * 4);
    for n in [40, w as u32, h as u32] {
        v.extend(n.to_le_bytes());
    }
    v.extend([1, 0, 32, 0]); // düzlem, bit
    for n in [0, (w * h * 4) as u32, 0, 0, 0, 0] {
        v.extend(n.to_le_bytes());
    }
    for row in px.chunks_exact(w.max(1)).rev() {
        for c in row {
            v.extend([c.b(), c.g(), c.r(), 255]);
        }
    }
    v
}

#[cfg(windows)]
mod imp {
    use super::{dib, Color32};
    use windows_sys::Win32::Foundation::{GlobalFree, HWND};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_DIB: u32 = 8;

    pub fn supported() -> bool {
        true
    }

    /// Panoya verilen belleği artık sistem bırakır
    unsafe fn put(format: u32, bytes: &[u8]) -> bool {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if format == 0 || mem.is_null() {
            return false;
        }
        let to = GlobalLock(mem);
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.cast::<u8>(), bytes.len());
            GlobalUnlock(mem);
            if !SetClipboardData(format, mem).is_null() {
                return true;
            }
        }
        GlobalFree(mem);
        false
    }

    pub fn copy_image(owner: isize, png: &[u8], size: [usize; 2], px: &[Color32]) -> bool {
        let name: Vec<u16> = "PNG\0".encode_utf16().collect();
        unsafe {
            // başka bir program o anda panoyu tutuyor olabilir
            let open = (0..5).any(|k| {
                if k > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                OpenClipboard(owner as HWND) != 0
            });
            if !open {
                return false;
            }
            EmptyClipboard();
            let a = put(RegisterClipboardFormatW(name.as_ptr()), png);
            let b = put(CF_DIB, &dib(size, px));
            CloseClipboard();
            a || b
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Color32;
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;

    /// Oturumda çalışan araç ve seçenekleri
    fn tool() -> Option<&'static [&'static str]> {
        static TOOL: OnceLock<Option<&'static [&'static str]>> = OnceLock::new();
        *TOOL.get_or_init(|| {
            let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
            let wl: &[&str] = &["wl-copy", "-t", "image/png"];
            let x: &[&str] = &["xclip", "-selection", "clipboard", "-t", "image/png"];
            let has = |t: &&&[&str]| {
                let dirs = std::env::var_os("PATH").unwrap_or_default();
                std::env::split_paths(&dirs).any(|d| d.join(t[0]).is_file())
            };
            [(wayland, wl), (true, x)]
                .iter()
                .filter(|t| t.0)
                .map(|t| &t.1)
                .find(has)
                .copied()
        })
    }

    pub fn supported() -> bool {
        tool().is_some()
    }

    pub fn copy_image(_owner: isize, png: &[u8], _size: [usize; 2], _px: &[Color32]) -> bool {
        let Some(t) = tool() else { return false };
        let child = Command::new(t[0])
            .args(&t[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return false };
        // araç panoyu beklediği için arkada yaşar; bitmesi beklenmez
        child.stdin.take().is_some_and(|mut i| i.write_all(png).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmaps_are_bottom_up_bgra() {
        let px = [Color32::RED, Color32::GREEN, Color32::BLUE, Color32::WHITE];
        let v = dib([2, 2], &px);
        assert_eq!(v.len(), 40 + 16);
        assert_eq!(&v[..16], &[40, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0]);
        // ilk yazılan alt satır: mavi, beyaz
        assert_eq!(&v[40..48], &[255, 0, 0, 255, 255, 255, 255, 255]);
        assert_eq!(&v[48..52], &[0, 0, 255, 255]);
    }
}
