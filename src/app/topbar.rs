//! Rust, app/topbar.rs, üst çubuk — geri/ileri, hap biçimli arama, sağda mini/görselleştirici/ayarlar/profil + bildirim

use super::App;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Color32, Layout, Rect, RichText, Sense};

impl App {
    pub(super) fn topbar(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        ui.horizontal(|ui| {
            ui.set_height(48.0);
            ui.spacing_mut().item_spacing.x = 8.0;
            let can_back = !self.back_stack.is_empty();
            let can_fwd = !self.fwd_stack.is_empty();
            if nav_circle(ui, Icon::Back, can_back)
                .on_hover_text(t!("Geri", "Back"))
                .clicked()
                && can_back
            {
                self.go_back();
            }
            if nav_circle(ui, Icon::Forward, can_fwd)
                .on_hover_text(t!("İleri", "Forward"))
                .clicked()
                && can_fwd
            {
                self.go_forward();
            }
            ui.add_space(8.0);

            // arama hapı
            let w = (ui.available_width() - 260.0).clamp(220.0, 480.0);
            let (rect, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
            let id = egui::Id::new("search_field");
            let focused = ui.memory(|m| m.has_focus(id));
            ui.painter().rect_filled(rect, 20.0, p.surface);
            if focused {
                ui.painter()
                    .rect_stroke(rect, 20.0, egui::Stroke::new(2.0_f32, p.text));
            }
            icons::paint(
                ui.painter(),
                Icon::Search,
                Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(18.0, 18.0)),
                p.secondary,
            );
            let edit_rect = Rect::from_min_max(
                pos2(rect.left() + 44.0, rect.top() + 4.0),
                pos2(rect.right() - 14.0, rect.bottom() - 4.0),
            );
            let edit = ui.put(
                edit_rect,
                egui::TextEdit::singleline(&mut self.query)
                    .id(id)
                    .frame(false)
                    .vertical_align(Align::Center)
                    .font(theme::regular(15.0))
                    .hint_text(t!(
                        "Ne dinlemek istersin? Ya da bir SoundCloud linki yapıştır",
                        "What do you want to play? Or paste a SoundCloud link"
                    )),
            );
            if self.focus_search {
                self.focus_search = false;
                edit.request_focus();
            }
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.submit_search();
            }
            if self.searching {
                ui.spinner();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // profil
                if let Some(me) = self.me.clone() {
                    let url = me
                        .avatar_url
                        .as_ref()
                        .map(|u| u.replacen("-large.", "-t67x67.", 1));
                    let tex = url.as_deref().and_then(|u| self.art_tex(u));
                    let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                    ui.painter().circle_filled(r.center(), 18.0, p.surface);
                    super::widgets::art(ui, r.shrink(4.0), tex, me.id, 0.0, true);
                    if resp
                        .on_hover_text(&me.username)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.open_settings();
                    }
                } else if super::widgets::pill(ui, t!("Giriş yap", "Sign in"), true).clicked() {
                    self.login_open = true;
                }
                if icons::button(ui, Icon::Gear, 34.0, self.page.view == super::View::Settings)
                    .on_hover_text(t!("Ayarlar", "Settings"))
                    .clicked()
                {
                    self.open_settings();
                }
                if icons::button(ui, Icon::Viz, 34.0, self.page.view == super::View::Visualizer)
                    .on_hover_text(t!("Görselleştirici", "Visualizer"))
                    .clicked()
                {
                    self.open_visualizer();
                }
                if icons::button(ui, Icon::Mini, 34.0, false)
                    .on_hover_text(t!("Mini oynatıcı (Ctrl+M)", "Mini player (Ctrl+M)"))
                    .clicked()
                {
                    self.set_mini(true);
                }
                if let Some((tag, url)) = self.update.clone() {
                    let btn = egui::Button::new(
                        RichText::new(tf!("Yeni sürüm: {}", "New version: {}", tag))
                            .font(theme::bold(13.0))
                            .color(p.on_accent),
                    )
                    .fill(p.accent)
                    .rounding(16.0);
                    if ui
                        .add(btn)
                        .on_hover_text(t!("İndirme sayfasını açar", "Opens the download page"))
                        .clicked()
                    {
                        self.ctx.open_url(egui::OpenUrl::new_tab(url));
                    }
                }
                if let Some((msg, is_err, _)) = self.notice.clone() {
                    let color = if is_err { p.error } else { p.secondary };
                    ui.add(egui::Label::new(RichText::new(msg).size(13.0).color(color)).truncate());
                }
            });
        });
    }
}

fn nav_circle(ui: &mut egui::Ui, icon: Icon, enabled: bool) -> egui::Response {
    let p = theme::p();
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let fill = Color32::from_black_alpha(if p.dark { 140 } else { 20 });
    ui.painter().circle_filled(rect.center(), 16.0, fill);
    let color = if !enabled {
        p.faint
    } else if resp.hovered() {
        p.text
    } else {
        p.secondary
    };
    icons::paint(ui.painter(), icon, rect.shrink(10.0), color);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}
