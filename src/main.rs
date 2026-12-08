#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Rust, main.rs, dalga — native SoundCloud istemcisi, eframe (glow) + rodio, Windows/Linux/macOS

mod app;
mod icons;
mod player;
mod sc;
mod util;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("dalga")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([760.0, 480.0]),
        vsync: true,
        ..Default::default()
    };
    eframe::run_native("dalga", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
