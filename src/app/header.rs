//! Rust, app/header.rs, SoundCloud tarzı üst çubuk — logo, Ana Sayfa/Akış/Kitaplık sekmeleri, arama, profil menüsü

use super::{App, LibTab, View};
use crate::icons::{self, Icon};
use crate::sc::{Entry, EntryKind};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Align2, Frame, Layout, Rect, RichText, Sense, Stroke};

pub(super) const CONTENT_MAX: f32 = 1240.0;

enum HAct {
    Home,
    Feed,
    Library(LibTab),
    Profile,
    Settings,
    Shortcuts,
    Visualizer,
    Mini,
    Logout,
    Login,
    Back,
    Forward,
    Stats,
}

impl App {
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let mut act: Option<HAct> = None;
        egui::TopBottomPanel::top("header")
            .exact_height(48.0)
            .frame(
                Frame::none()
                    .fill(p.header)
                    .stroke(Stroke::new(1.0_f32, p.outline)),
            )
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let w = full.width().min(CONTENT_MAX);
                let r = Rect::from_center_size(full.center(), vec2(w, full.height()));
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let ui = &mut ui;
                ui.spacing_mut().item_spacing.x = 0.0;

                // geri / ileri
                let (n, h) = (p.header_sub, p.header_text);
                let faint = p.header_sub.gamma_multiply(0.4);
                let back_ok = !self.back_stack.is_empty();
                let fwd_ok = !self.fwd_stack.is_empty();
                if icons::button_colored(
                    ui,
                    Icon::Back,
                    30.0,
                    if back_ok { n } else { faint },
                    if back_ok { h } else { faint },
                )
                .on_hover_text(t!("Geri (Alt+←)", "Back (Alt+←)"))
                .clicked()
                    && back_ok
                {
                    act = Some(HAct::Back);
                }
                if icons::button_colored(
                    ui,
                    Icon::Forward,
                    30.0,
                    if fwd_ok { n } else { faint },
                    if fwd_ok { h } else { faint },
                )
                .on_hover_text(t!("İleri (Alt+→)", "Forward (Alt+→)"))
                .clicked()
                    && fwd_ok
                {
                    act = Some(HAct::Forward);
                }
                ui.add_space(10.0);

                // logo
                let (lr, lresp) = ui.allocate_exact_size(vec2(132.0, 48.0), Sense::click());
                logo(ui.painter(), lr, p.header_text);
                if lresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    act = Some(HAct::Home);
                }
                ui.add_space(10.0);

                // sekmeler
                for (label, view, a) in [
                    (t!("Ana Sayfa", "Home"), View::Home, 0),
                    (t!("Akış", "Feed"), View::Feed, 1),
                    (t!("Kitaplık", "Library"), View::Library, 2),
                ] {
                    let active = self.page.view == view;
                    if tab(ui, label, active).clicked() {
                        act = Some(match a {
                            0 => HAct::Home,
                            1 => HAct::Feed,
                            _ => HAct::Library(LibTab::Overview),
                        });
                    }
                }
                ui.add_space(14.0);

                // arama kutusu
                let right_w = if self.me.is_some() { 200.0 } else { 220.0 }
                    + if self.update.is_some() { 230.0 } else { 0.0 };
                let sw = (ui.available_width() - right_w).clamp(200.0, 560.0);
                let (sr, _) = ui.allocate_exact_size(vec2(sw, 32.0), Sense::hover());
                ui.painter().rect_filled(sr, 4.0, p.header_field);
                let id = egui::Id::new("search_field");
                let edit = ui.put(
                    Rect::from_min_max(
                        pos2(sr.left() + 10.0, sr.top() + 2.0),
                        pos2(sr.right() - 34.0, sr.bottom() - 2.0),
                    ),
                    egui::TextEdit::singleline(&mut self.query)
                        .id(id)
                        .frame(false)
                        .vertical_align(Align::Center)
                        .font(theme::regular(14.0))
                        .hint_text(t!(
                            "Ara ya da SoundCloud linki yapıştır",
                            "Search or paste a SoundCloud link"
                        )),
                );
                let glass = Rect::from_center_size(pos2(sr.right() - 17.0, sr.center().y), vec2(16.0, 16.0));
                let gresp = ui.interact(glass.expand(6.0), id.with("go"), Sense::click());
                icons::paint(
                    ui.painter(),
                    Icon::Search,
                    glass,
                    if gresp.hovered() { p.text } else { p.secondary },
                );
                if self.focus_search {
                    self.focus_search = false;
                    edit.request_focus();
                }
                if edit.changed() {
                    self.query_changed();
                }
                // öneri listesinde ok tuşlarıyla gezin
                if edit.has_focus() && !self.suggest.is_empty() {
                    let n = self.suggest.len();
                    if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                        self.suggest_sel = Some(self.suggest_sel.map_or(0, |k| (k + 1) % n));
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                        self.suggest_sel = Some(self.suggest_sel.map_or(n - 1, |k| (k + n - 1) % n));
                    }
                }
                if (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || gresp.clicked() {
                    if let Some(k) = self.suggest_sel.take() {
                        if let Some(q) = self.suggest.get(k) {
                            self.query = q.clone();
                        }
                    }
                    self.suggest.clear();
                    self.submit_search();
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.suggest.clear();
                }
                self.suggestions_popup(ui.ctx(), sr, edit.has_focus());

                // sağ taraf
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if let Some(me) = self.me.clone() {
                        let url = me
                            .avatar_url
                            .as_ref()
                            .map(|u| u.replacen("-large.", "-t67x67.", 1));
                        let tex = url.as_deref().and_then(|u| self.art_tex(u));
                        let (pr, presp) = ui.allocate_exact_size(vec2(52.0, 48.0), Sense::click());
                        let av =
                            Rect::from_center_size(pos2(pr.left() + 16.0, pr.center().y), vec2(26.0, 26.0));
                        super::widgets::art(ui, av, tex, me.id, 0.0, true);
                        icons::paint(
                            ui.painter(),
                            Icon::Chevron,
                            Rect::from_center_size(pos2(pr.right() - 12.0, pr.center().y), vec2(10.0, 10.0)),
                            if presp.hovered() {
                                p.header_text
                            } else {
                                p.header_sub
                            },
                        );
                        let presp = presp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let popup = ui.make_persistent_id("profile_menu");
                        if presp.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(popup));
                        }
                        egui::popup_below_widget(
                            ui,
                            popup,
                            &presp,
                            egui::PopupCloseBehavior::CloseOnClick,
                            |ui| {
                                ui.set_min_width(200.0);
                                ui.label(RichText::new(&me.username).font(theme::bold(14.0)));
                                ui.separator();
                                if ui.button(t!("Profilim", "Profile")).clicked() {
                                    act = Some(HAct::Profile);
                                }
                                if ui.button(t!("Beğeniler", "Likes")).clicked() {
                                    act = Some(HAct::Library(LibTab::Likes));
                                }
                                if ui.button(t!("Playlist'ler", "Playlists")).clicked() {
                                    act = Some(HAct::Library(LibTab::Playlists));
                                }
                                if ui.button(t!("Takip edilenler", "Following")).clicked() {
                                    act = Some(HAct::Library(LibTab::Following));
                                }
                                if ui.button(t!("Yerel listeler", "Local playlists")).clicked() {
                                    act = Some(HAct::Library(LibTab::Local));
                                }
                                if ui.button(t!("Geçmiş", "History")).clicked() {
                                    act = Some(HAct::Library(LibTab::History));
                                }
                                if ui.button(t!("İstatistiklerin", "Your stats")).clicked() {
                                    act = Some(HAct::Stats);
                                }
                                ui.separator();
                                if ui.button(t!("Ayarlar", "Settings")).clicked() {
                                    act = Some(HAct::Settings);
                                }
                                if ui
                                    .button(t!("Klavye kısayolları", "Keyboard shortcuts"))
                                    .clicked()
                                {
                                    act = Some(HAct::Shortcuts);
                                }
                                ui.separator();
                                if ui.button(t!("Çıkış yap", "Sign out")).clicked() {
                                    act = Some(HAct::Logout);
                                }
                            },
                        );
                    } else {
                        let btn = egui::Button::new(
                            RichText::new(t!("Giriş yap", "Sign in"))
                                .font(theme::bold(13.0))
                                .color(p.header_text),
                        )
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, p.header_sub))
                        .rounding(4.0)
                        .min_size(vec2(0.0, 30.0));
                        if ui
                            .add(btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            act = Some(HAct::Login);
                        }
                    }
                    ui.add_space(6.0);
                    let settings_active = self.page.view == View::Settings;
                    if icons::button_colored(
                        ui,
                        Icon::Gear,
                        34.0,
                        if settings_active { p.accent } else { n },
                        h,
                    )
                    .on_hover_text(t!("Ayarlar", "Settings"))
                    .clicked()
                    {
                        act = Some(HAct::Settings);
                    }
                    let viz_active = self.page.view == View::Visualizer;
                    if icons::button_colored(ui, Icon::Viz, 34.0, if viz_active { p.accent } else { n }, h)
                        .on_hover_text(t!("Görselleştirici", "Visualizer"))
                        .clicked()
                    {
                        act = Some(HAct::Visualizer);
                    }
                    if icons::button_colored(ui, Icon::Mini, 34.0, n, h)
                        .on_hover_text(t!("Mini oynatıcı (Ctrl+M)", "Mini player (Ctrl+M)"))
                        .clicked()
                    {
                        act = Some(HAct::Mini);
                    }
                    if let Some(label) = self.update_label() {
                        ui.add_space(6.0);
                        if self.update_progress.is_some() {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(200));
                        }
                        let r = ui.add(
                            egui::Button::new(RichText::new(label).font(theme::bold(13.0)).color(p.accent))
                                .fill(egui::Color32::TRANSPARENT)
                                .frame(false),
                        );
                        if r.on_hover_text(t!(
                            "Tarayıcı açmadan indirip kurar",
                            "Downloads and installs it without a browser"
                        ))
                        .clicked()
                        {
                            self.start_update();
                        }
                    }
                });
            });

        match act {
            Some(HAct::Home) => self.go_home(),
            Some(HAct::Feed) => self.open_feed(),
            Some(HAct::Library(t)) => self.open_lib_tab(t),
            Some(HAct::Profile) => {
                if let Some(me) = self.me.clone() {
                    self.open_entry(Entry {
                        kind: EntryKind::User(me.id),
                        title: me.username.clone(),
                        subtitle: String::new(),
                        art_url: me
                            .avatar_url
                            .as_ref()
                            .map(|u| u.replacen("-large.", "-t67x67.", 1)),
                        url: me.permalink_url.clone(),
                    });
                }
            }
            Some(HAct::Settings) => self.open_settings(),
            Some(HAct::Stats) => self.open_stats(),
            Some(HAct::Shortcuts) => self.shortcuts_open = true,
            Some(HAct::Visualizer) => self.open_visualizer(),
            Some(HAct::Mini) => self.set_mini(true),
            Some(HAct::Logout) => self.logout(),
            Some(HAct::Login) => self.login_open = true,
            Some(HAct::Back) => self.go_back(),
            Some(HAct::Forward) => self.go_forward(),
            None => {}
        }
    }
}

/// Bulut gibi yükselen çubuklar + yazı
fn logo(p: &egui::Painter, r: Rect, color: egui::Color32) {
    let pal = theme::p();
    let base = r.center().y + 9.0;
    for (i, h) in [0.35f32, 0.55, 0.8, 1.0, 0.75, 0.5].iter().enumerate() {
        let x = r.left() + 2.0 + i as f32 * 4.6;
        p.rect_filled(
            Rect::from_min_max(pos2(x, base - 18.0 * h), pos2(x + 3.0, base)),
            1.0,
            pal.accent,
        );
    }
    p.text(
        pos2(r.left() + 34.0, r.center().y),
        Align2::LEFT_CENTER,
        "RustCloud",
        theme::bold(17.0),
        color,
    );
}

/// Üst çubuk sekmesi: seçiliyse beyaz yazı + altta beyaz çizgi
fn tab(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let p = theme::p();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::bold(14.0), p.header_text);
    let (r, resp) = ui.allocate_exact_size(vec2(galley.size().x + 28.0, 48.0), Sense::click());
    if active {
        ui.painter()
            .rect_filled(r, 0.0, egui::Color32::from_black_alpha(70));
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(r.left() + 6.0, r.bottom() - 2.0),
                pos2(r.right() - 6.0, r.bottom()),
            ),
            0.0,
            p.header_text,
        );
    }
    let color = if active || resp.hovered() {
        p.header_text
    } else {
        p.header_sub
    };
    ui.painter()
        .galley(r.center() - galley.size() / 2.0, galley, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    /// Arama kutusunun altında SoundCloud önerileri
    fn suggestions_popup(&mut self, ctx: &egui::Context, field: Rect, focused: bool) {
        let p = theme::p();
        if self.suggest.is_empty() || self.query.trim().is_empty() {
            self.suggest_rect = None;
            return;
        }
        // tıklarken kutu odağı kaybeder; imleç listenin üstündeyse açık tut
        let over = ctx
            .input(|i| i.pointer.hover_pos())
            .zip(self.suggest_rect)
            .is_some_and(|(hp, r)| r.contains(hp));
        if !focused && !over {
            self.suggest_rect = None;
            return;
        }
        let mut pick: Option<String> = None;
        let area = egui::Area::new(egui::Id::new("search_suggest"))
            .fixed_pos(pos2(field.left(), field.bottom() + 4.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::none()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.outline))
                    .rounding(4.0)
                    .shadow(egui::epaint::Shadow {
                        offset: vec2(0.0, 4.0),
                        blur: 12.0,
                        spread: 0.0,
                        color: egui::Color32::from_black_alpha(80),
                    })
                    .inner_margin(egui::Margin::symmetric(0.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_width(field.width());
                        let (hr, _) = ui.allocate_exact_size(vec2(field.width(), 26.0), Sense::hover());
                        ui.painter().text(
                            pos2(hr.left() + 12.0, hr.center().y),
                            Align2::LEFT_CENTER,
                            tf!("“{}” için ara", "Search for “{}”", self.query.trim()),
                            theme::bold(13.0),
                            p.text,
                        );
                        for (k, s) in self.suggest.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(field.width(), 30.0), Sense::click());
                            let sel = self.suggest_sel == Some(k);
                            if sel || resp.hovered() {
                                ui.painter().rect_filled(r, 0.0, p.surface_hi);
                            }
                            icons::paint(
                                ui.painter(),
                                Icon::Search,
                                Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(12.0, 12.0)),
                                p.secondary,
                            );
                            ui.painter().text(
                                pos2(r.left() + 36.0, r.center().y),
                                Align2::LEFT_CENTER,
                                s,
                                theme::regular(14.0),
                                p.text,
                            );
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                pick = Some(s.clone());
                            }
                        }
                    });
            });
        self.suggest_rect = Some(area.response.rect);
        if let Some(q) = pick {
            self.query = q;
            self.suggest.clear();
            self.suggest_sel = None;
            self.suggest_rect = None;
            self.submit_search();
        }
    }
}
