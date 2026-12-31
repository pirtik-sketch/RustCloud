//! Rust, app/outputs.rs, ses çıkışları arasında tek tuşla geçiş (Ctrl+O): kulaklık ↔ hoparlör. Hangilerinin arasında
//! gezileceği ayarlardan seçilir; seçilmediyse takılı olanların hepsi.

use super::{App, Msg};
use crate::player;
use eframe::egui;

impl App {
    /// Sıradaki çıkışa geç; çıkışları sormak zaman alabildiği için arka planda
    pub(super) fn switch_output(&mut self) {
        let (player, pick) = (self.player.clone(), self.settings.outputs.clone());
        self.spawn(move || Msg::Output(player.next_output(&pick)));
    }

    /// Ses başka çıkışa geçti (kısayolla, komutla ya da buradan)
    pub(super) fn output_changed(&mut self, to: Option<String>) {
        let Some(name) = to else {
            self.notify(
                t!(
                    "Geçecek başka ses çıkışı yok",
                    "There's no other output to switch to"
                ),
                false,
            );
            return;
        };
        let shown = if name.is_empty() {
            player::default_device_name().unwrap_or_default()
        } else {
            name.clone()
        };
        self.settings.output_device = name;
        self.save_settings();
        self.notify(tf!("Ses çıkışı: {}", "Audio output: {}", shown), false);
    }

    /// Ses çıkışını elle seç; boş = sistem varsayılanı
    pub(super) fn choose_output(&mut self, name: String) {
        if name != self.settings.output_device {
            self.player.set_device(&name);
            self.settings.output_device = name;
            self.save_settings();
        }
    }

    /// Hoparlör simgesine sağ tıklayınca: çıkış listesi
    pub(super) fn output_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(220.0);
        let id = egui::Id::new("output_menu");
        let list: Vec<String> = match ui.data(|d| d.get_temp(id)) {
            Some(l) => l,
            None => {
                let l = player::output_devices();
                ui.data_mut(|d| d.insert_temp(id, l.clone()));
                l
            }
        };
        let mut pick = None;
        let now = &self.settings.output_device;
        let def = t!("Sistem varsayılanı", "System default");
        if ui.selectable_label(now.is_empty(), def).clicked() {
            pick = Some(String::new());
        }
        for d in &list {
            if ui.selectable_label(now == d, d).clicked() {
                pick = Some(d.clone());
            }
        }
        ui.separator();
        if ui
            .button(t!("Sıradakine geç  (Ctrl+O)", "Switch to the next one  (Ctrl+O)"))
            .clicked()
        {
            self.switch_output();
            ui.close_menu();
        }
        if let Some(name) = pick {
            self.choose_output(name);
            ui.close_menu();
        }
    }
}
