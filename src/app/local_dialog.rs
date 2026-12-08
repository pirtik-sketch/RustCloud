//! Rust, app/local_dialog.rs, yerel liste penceresi — yeni liste, yeniden adlandır, silme onayı

use super::{App, LocalDialog};
use crate::theme;
use eframe::egui::{self, vec2, Align2, RichText};

enum Done {
    Keep,
    Cancel,
    Create(String, Vec<crate::sc::Track>),
    Rename(u64, String),
    Delete(u64),
}

impl App {
    pub(super) fn local_dialog_window(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.local_dialog.as_mut() else {
            return;
        };
        let p = theme::p();
        let title = match dialog {
            LocalDialog::New { .. } => t!("Yeni yerel liste", "New local playlist"),
            LocalDialog::Rename { .. } => t!("Listeyi yeniden adlandır", "Rename playlist"),
            LocalDialog::Delete { .. } => t!("Listeyi sil", "Delete playlist"),
        };
        let mut done = Done::Keep;
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::Window::new(title)
            .id(egui::Id::new("local_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .fixed_size(vec2(380.0, 0.0))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                match dialog {
                    LocalDialog::New { name, tracks } => {
                        let hint = if tracks.is_empty() {
                            t!(
                                "Liste bu bilgisayarda saklanır.",
                                "The playlist is stored on this computer."
                            )
                            .to_owned()
                        } else {
                            tf!(
                                "{} parça eklenecek. Liste bu bilgisayarda saklanır.",
                                "{} tracks will be added. The playlist is stored on this computer.",
                                tracks.len()
                            )
                        };
                        ui.label(RichText::new(hint).size(13.0).color(p.secondary));
                        ui.add_space(8.0);
                        let r = ui.add(
                            egui::TextEdit::singleline(name)
                                .hint_text(t!("Liste adı", "Playlist name"))
                                .desired_width(f32::INFINITY),
                        );
                        r.request_focus();
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let ok = !name.trim().is_empty();
                            if ui
                                .add_enabled(ok, egui::Button::new(t!("Oluştur", "Create")))
                                .clicked()
                                || (ok && enter)
                            {
                                done = Done::Create(name.clone(), std::mem::take(tracks));
                            }
                            if ui.button(t!("Vazgeç", "Cancel")).clicked() {
                                done = Done::Cancel;
                            }
                        });
                    }
                    LocalDialog::Rename { id, name } => {
                        let r = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                        r.request_focus();
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let ok = !name.trim().is_empty();
                            if ui
                                .add_enabled(ok, egui::Button::new(t!("Kaydet", "Save")))
                                .clicked()
                                || (ok && enter)
                            {
                                done = Done::Rename(*id, name.clone());
                            }
                            if ui.button(t!("Vazgeç", "Cancel")).clicked() {
                                done = Done::Cancel;
                            }
                        });
                    }
                    LocalDialog::Delete { id, name } => {
                        ui.label(tf!(
                            "“{}” silinsin mi? Bu geri alınamaz.",
                            "Delete “{}”? This can't be undone.",
                            name
                        ));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let del = egui::Button::new(
                                RichText::new(t!("Sil", "Delete")).color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(200, 50, 40));
                            if ui.add(del).clicked() {
                                done = Done::Delete(*id);
                            }
                            if ui.button(t!("Vazgeç", "Cancel")).clicked() {
                                done = Done::Cancel;
                            }
                        });
                    }
                }
            });
        if esc && matches!(done, Done::Keep) {
            done = Done::Cancel;
        }
        match done {
            Done::Keep => {}
            Done::Cancel => self.local_dialog = None,
            Done::Create(name, tracks) => {
                self.local_dialog = None;
                self.create_local(name, tracks);
            }
            Done::Rename(id, name) => {
                self.local_dialog = None;
                self.rename_local(id, name);
            }
            Done::Delete(id) => {
                self.local_dialog = None;
                self.delete_local(id);
            }
        }
    }
}
