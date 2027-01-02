#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Rust, main.rs, rustcloud — native SoundCloud istemcisi, eframe (glow) + rodio, Windows/Linux/macOS

#[macro_use]
mod i18n;
mod alarm;
mod ambience;
mod ambient;
mod app;
mod audio;
mod badges;
mod beat;
mod blank;
mod cache;
mod capture;
mod chapters;
mod clip;
mod continuer;
mod desktop;
mod discord;
mod dj;
mod dsp;
mod duck;
mod ears;
mod eq;
mod files;
mod fingerprint;
mod focus;
mod fonts;
mod gate;
mod headphones;
mod highlight;
mod history;
mod icons;
mod import;
mod jam;
mod lastfm;
mod listenbrainz;
mod local;
mod loudness;
mod lyrics;
mod memories;
mod net;
mod newyear;
mod notes;
mod notify;
mod order;
mod other;
mod phone;
mod player;
mod probe;
mod qr;
mod raster;
mod reading;
mod remote;
mod rules;
mod sc;
mod scene;
mod scratch;
mod session;
mod settings;
mod skin;
mod sounds;
mod stats;
mod taskbar;
mod theme;
mod themes;
mod translate;
mod updater;
mod util;
mod versions;
mod viz;
mod winext;
mod yaml;
mod yt;

use eframe::egui;
use std::io::Write;

fn main() -> eframe::Result<()> {
    install_crash_log();

    // Teşhis: `rustcloud --probe <arama>` → indir, çöz, sar; sonucu stdout'a yaz (pencere açmaz)
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--probe-write") {
        std::process::exit(probe::run_write());
    }
    if args.get(1).map(String::as_str) == Some("--probe-track") {
        let what = args.get(2).map(String::as_str).unwrap_or_default();
        std::process::exit(probe::run_track(what));
    }
    if args.get(1).map(String::as_str) == Some("--probe") {
        let query = args.get(2).map(String::as_str).unwrap_or("lofi");
        std::process::exit(probe::run(query));
    }
    // komut satırı: çalışan bir RustCloud varsa iş ona verilir
    i18n::apply(settings::load().lang);
    if let Some(code) = remote::at_start(args.get(1..).unwrap_or_default()) {
        std::process::exit(code);
    }
    updater::cleanup();
    // Windows: arka plandayken (alt-tab, oyun) de ses kesilmesin diye süreç önceliği "normalin üstü"
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, SetPriorityClass, ABOVE_NORMAL_PRIORITY_CLASS,
        };
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustCloud")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 560.0])
            .with_icon(window_icon()),
        vsync: true,
        ..Default::default()
    };
    eframe::run_native(
        "RustCloud",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

/// Pencere/görev çubuğu simgesi (exe'nin kendi simgesi build.rs ile gömülür).
fn window_icon() -> egui::IconData {
    let png = include_bytes!("../assets/icon-256.png");
    match image::load_from_memory(png) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            egui::IconData {
                rgba: rgba.into_raw(),
                width,
                height,
            }
        }
        Err(_) => egui::IconData::default(),
    }
}

/// Her panic exe'nin yanındaki rustcloud-crash.log'a eklenir (pencere modunda konsol yok).
fn install_crash_log() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("rustcloud-crash.log")))
            .unwrap_or_else(|| std::env::temp_dir().join("rustcloud-crash.log"));
        let thread = std::thread::current().name().unwrap_or("isimsiz").to_owned();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "[{} thread={thread}] {info}", env!("APP_VERSION"));
        }
        default_hook(info);
    }));
}
