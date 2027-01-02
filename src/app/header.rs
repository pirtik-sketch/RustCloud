//! Rust, app/header.rs, SoundCloud tarzı üst çubuk — logo, Ana Sayfa/Akış/Kitaplık sekmeleri, arama, kişisel menü.
//! Menü hesapsız da eksiksizdir; SoundCloud hesabı bağlamak yalnızca isteğe bağlı bir satırdır.

use super::{App, LibTab, View};
use crate::icons::{self, Icon};
use crate::sc::{Entry, EntryKind};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align, Align2, Frame, Layout, Rect, RichText, Sense, Stroke};

pub(super) const CONTENT_MAX: f32 = 1240.0;
/// Sağdaki beş düğme ve kişi menüsü
const RIGHT: f32 = 252.0;

enum HAct {
    Home,
    Feed,
    Explore,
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
    Import,
    Jam,
    Palette,
    Quiz,
    Phone,
}

impl App {
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let mut act: Option<HAct> = None;
        egui::TopBottomPanel::top("header")
            .exact_height(48.0)
            .show_separator_line(false)
            .frame(Frame::none().fill(p.header))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui.painter().hline(
                    full.x_range(),
                    full.bottom() - 0.5,
                    Stroke::new(1.0_f32, p.outline),
                );
                let w = full.width().min(CONTENT_MAX);
                let r = Rect::from_center_size(full.center(), vec2(w - 12.0, full.height()));
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let ui = &mut ui;
                ui.spacing_mut().item_spacing.x = 0.0;

                let mut tabs = vec![
                    (t!("Ana Sayfa", "Home"), View::Home, 0),
                    (t!("Akış", "Feed"), View::Feed, 1),
                    (t!("Keşfet", "Discover"), View::Explore, 3),
                    (t!("Kitaplık", "Library"), View::Library, 2),
                ];
                let tube = self.settings.tube;
                if tube {
                    tabs.remove(1); // akış SoundCloud'undur
                }
                // dar pencerede ve büyütülmüş arayüzde arama kutusu düğmelerin altına girmesin: sırayla logonun adı,
                // mini ve görselleştirici, sonra ok ve telefon düğmeleri, en sonda logo eksilir
                let wide = |ui: &egui::Ui, text: &str, size: f32| {
                    let g = ui
                        .painter()
                        .layout_no_wrap(text.to_owned(), theme::bold(size), p.header_text);
                    g.size().x
                };
                let named: f32 = tabs.iter().map(|t| wide(ui, t.0, 14.0) + 28.0).sum();
                let labels = [self.update_label(false), self.update_label(true)];
                let news = labels.map(|l| l.map_or(0.0, |l| wide(ui, &l, 13.0) + 24.0));
                let have = ui.available_width() - named - 14.0;
                let switch = [false, true].map(|short| super::tube::switch_width(ui, short));
                let room = |k: usize| {
                    let arrows = if k > 2 { 0.0 } else { 70.0 };
                    let logo = [142.0, 44.0, 44.0, 44.0, 0.0][k];
                    have - arrows
                        - logo
                        - switch[(k > 0) as usize]
                        - (RIGHT - 76.0 * k.clamp(1, 3).saturating_sub(1) as f32)
                        - if k < 4 { news[k.min(1)] } else { 0.0 }
                };
                let less = (0..4)
                    .find(|&k| room(k) >= if k == 0 { 180.0 } else { 130.0 })
                    .unwrap_or(4);

                // geri / ileri
                let (n, h) = (p.header_sub, p.header_text);
                let faint = p.header_sub.gamma_multiply(0.4);
                let back_ok = !self.back_stack.is_empty();
                let fwd_ok = !self.fwd_stack.is_empty();
                if less < 3
                    && icons::button_colored(
                        ui,
                        Icon::Back,
                        30.0,
                        if back_ok { n } else { faint },
                        if back_ok { h } else { faint },
                    )
                    .on_hover_text(t!("Geri (Alt+← ya da fare)", "Back (Alt+← or mouse)"))
                    .clicked()
                    && back_ok
                {
                    act = Some(HAct::Back);
                }
                if less < 3
                    && icons::button_colored(
                        ui,
                        Icon::Forward,
                        30.0,
                        if fwd_ok { n } else { faint },
                        if fwd_ok { h } else { faint },
                    )
                    .on_hover_text(t!("İleri (Alt+→ ya da fare)", "Forward (Alt+→ or mouse)"))
                    .clicked()
                    && fwd_ok
                {
                    act = Some(HAct::Forward);
                }
                if less < 3 {
                    ui.add_space(10.0);
                }

                // logo
                if less < 4 {
                    let logo_w = if less > 0 { 34.0 } else { 132.0 };
                    let (lr, lresp) = ui.allocate_exact_size(vec2(logo_w, 48.0), Sense::click());
                    logo(ui.painter(), lr, p.header_text, less == 0);
                    if lresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        act = Some(HAct::Home);
                    }
                    ui.add_space(10.0);
                }
                self.tube_switch(ui, less > 0);
                ui.add_space(12.0);

                // sekmeler
                use super::tube::At;
                let at_home = matches!(self.tube_at(), Some(At::Home(_)));
                let at_explore = self.tube_at() == Some(&At::Explore);
                for (label, view, a) in tabs {
                    let active = match (tube, a) {
                        (true, 0) => at_home,
                        (true, 3) => at_explore,
                        _ => self.page.view == view || a == 3 && self.page.view.in_explore(),
                    };
                    if tab(ui, label, active).clicked() {
                        act = Some(match a {
                            0 => HAct::Home,
                            1 => HAct::Feed,
                            3 => HAct::Explore,
                            _ => HAct::Library(LibTab::Overview),
                        });
                    }
                }
                ui.add_space(14.0);

                // arama kutusu
                let sw = room(less).clamp(90.0, 560.0);
                let (sr, _) = ui.allocate_exact_size(vec2(sw, 32.0), Sense::hover());
                ui.painter().rect_filled(sr, theme::r(4.0, 16.0), p.header_field);
                let id = egui::Id::new("search_field");
                let edit = ui.put(
                    Rect::from_min_max(
                        pos2(sr.left() + theme::r(10.0, 14.0), sr.top() + 2.0),
                        pos2(sr.right() - 34.0, sr.bottom() - 2.0),
                    ),
                    egui::TextEdit::singleline(&mut self.query)
                        .id(id)
                        .frame(false)
                        .vertical_align(Align::Center)
                        .font(theme::regular(14.0))
                        .hint_text(if sw < 300.0 {
                            t!("Ara", "Search")
                        } else if tube {
                            t!(
                                "Ara ya da YouTube linki yapıştır",
                                "Search or paste a YouTube link"
                            )
                        } else {
                            t!(
                                "Ara ya da SoundCloud linki yapıştır",
                                "Search or paste a SoundCloud link"
                            )
                        }),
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
                    if let Some(a) = self.profile_menu(ui) {
                        act = Some(a);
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
                    let jam_on = self.jam.active();
                    if less < 3
                        && icons::button_colored(ui, Icon::People, 34.0, if jam_on { p.accent } else { n }, h)
                            .on_hover_text(t!("Birlikte dinle", "Listen together"))
                            .clicked()
                    {
                        act = Some(HAct::Jam);
                    }
                    let phone_on = self.phone_on();
                    if less < 3
                        && icons::button_colored(
                            ui,
                            Icon::Phone,
                            34.0,
                            if phone_on { p.accent } else { n },
                            h,
                        )
                        .on_hover_text(t!(
                            "Telefondan kumanda ve parti modu",
                            "Phone remote and party mode"
                        ))
                        .clicked()
                    {
                        act = Some(HAct::Phone);
                    }
                    let viz_active = self.page.view == View::Visualizer;
                    if less < 2
                        && icons::button_colored(
                            ui,
                            Icon::Viz,
                            34.0,
                            if viz_active { p.accent } else { n },
                            h,
                        )
                        .on_hover_text(t!("Görselleştirici", "Visualizer"))
                        .clicked()
                    {
                        act = Some(HAct::Visualizer);
                    }
                    if less < 2
                        && icons::button_colored(ui, Icon::Mini, 34.0, n, h)
                            .on_hover_text(t!("Mini oynatıcı (Ctrl+M)", "Mini player (Ctrl+M)"))
                            .clicked()
                    {
                        act = Some(HAct::Mini);
                    }
                    if let Some(label) = self.update_label(less > 0).filter(|_| less < 4) {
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
            Some(HAct::Explore) if self.settings.tube => self.open_tube_explore(),
            Some(HAct::Explore) => self.open_explore(),
            Some(HAct::Quiz) => self.open_quiz(),
            Some(HAct::Phone) => self.open_phone(0),
            Some(HAct::Shortcuts) => self.shortcuts_open = true,
            Some(HAct::Visualizer) => self.open_visualizer(),
            Some(HAct::Mini) => self.set_mini(true),
            Some(HAct::Logout) => self.logout(),
            Some(HAct::Login) => self.login_open = true,
            Some(HAct::Import) => self.open_importer(String::new()),
            Some(HAct::Jam) => self.jam.open = !self.jam.open,
            Some(HAct::Palette) => self.open_palette(),
            Some(HAct::Back) => self.nav_back(),
            Some(HAct::Forward) => self.nav_forward(),
            None => {}
        }
    }
}

impl App {
    /// Sağ üstteki kişi düğmesi ve menüsü (hesap olsun olmasın aynı kısayollar)
    fn profile_menu(&mut self, ui: &mut egui::Ui) -> Option<HAct> {
        let p = theme::p();
        let me = self.me.clone();
        let (pr, presp) = ui.allocate_exact_size(vec2(52.0, 48.0), Sense::click());
        let av = Rect::from_center_size(pos2(pr.left() + 16.0, pr.center().y), vec2(26.0, 26.0));
        match &me {
            Some(me) => {
                let url = me
                    .avatar_url
                    .as_ref()
                    .map(|u| u.replacen("-large.", "-t67x67.", 1));
                let tex = url.as_deref().and_then(|u| self.art_tex(u));
                super::widgets::art(ui, av, tex, me.id, 0.0, true);
            }
            None => {
                ui.painter()
                    .circle_filled(av.center(), 13.0, p.header_sub.gamma_multiply(0.3));
                icons::paint(ui.painter(), Icon::Person, av.shrink(6.0), p.header_text);
            }
        }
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
        let mut act = None;
        egui::popup_below_widget(ui, popup, &presp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(230.0);
            let mut item = |ui: &mut egui::Ui, icon: Icon, text: &str, a: HAct| {
                if menu_row(ui, icon, text).clicked() {
                    act = Some(a);
                }
            };
            if let Some(me) = &me {
                ui.label(RichText::new(&me.username).font(theme::bold(14.0)));
                ui.separator();
                item(ui, Icon::Person, t!("Profilim", "Profile"), HAct::Profile);
            }
            let lib = HAct::Library;
            item(ui, Icon::Heart, t!("Beğeniler", "Likes"), lib(LibTab::Likes));
            item(
                ui,
                Icon::Library,
                t!("Listelerim", "My playlists"),
                lib(LibTab::Local),
            );
            if me.is_some() {
                item(
                    ui,
                    Icon::Library,
                    t!("SoundCloud playlist'leri", "SoundCloud playlists"),
                    lib(LibTab::Playlists),
                );
            }
            item(
                ui,
                Icon::People,
                t!("Takip edilenler", "Following"),
                lib(LibTab::Following),
            );
            item(ui, Icon::Folder, t!("Dosyalarım", "My files"), lib(LibTab::Files));
            item(
                ui,
                Icon::Download,
                t!("Çevrimdışı", "Offline"),
                lib(LibTab::Offline),
            );
            item(ui, Icon::Clock, t!("Geçmiş", "History"), lib(LibTab::History));
            item(ui, Icon::Viz, t!("İstatistiklerin", "Your stats"), HAct::Stats);
            item(ui, Icon::Quiz, t!("Şarkı bilmece", "Name that song"), HAct::Quiz);
            ui.separator();
            item(
                ui,
                Icon::Import,
                t!("Spotify / YouTube'dan aktar", "Import from Spotify / YouTube"),
                HAct::Import,
            );
            item(
                ui,
                Icon::People,
                t!("Birlikte dinle", "Listen together"),
                HAct::Jam,
            );
            item(
                ui,
                Icon::Bolt,
                t!("Komut paleti (Ctrl+K)", "Command palette (Ctrl+K)"),
                HAct::Palette,
            );
            ui.separator();
            item(ui, Icon::Gear, t!("Ayarlar", "Settings"), HAct::Settings);
            item(
                ui,
                Icon::Keyboard,
                t!("Klavye kısayolları", "Keyboard shortcuts"),
                HAct::Shortcuts,
            );
            ui.separator();
            if me.is_some() {
                item(ui, Icon::Close, t!("Çıkış yap", "Sign out"), HAct::Logout);
            } else {
                item(
                    ui,
                    Icon::Link,
                    t!(
                        "SoundCloud hesabı bağla (isteğe bağlı)",
                        "Connect SoundCloud (optional)"
                    ),
                    HAct::Login,
                );
            }
        });
        act
    }
}

/// İkonlu menü satırı
pub(super) fn menu_row(ui: &mut egui::Ui, icon: Icon, text: &str) -> egui::Response {
    let p = theme::p();
    let g = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::regular(14.0), p.text);
    let w = (g.size().x + 48.0).max(ui.available_width());
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, theme::r(3.0, 7.0), p.surface_hi);
    }
    icons::paint(
        ui.painter(),
        icon,
        Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), vec2(13.0, 13.0)),
        if resp.hovered() { p.accent } else { p.secondary },
    );
    ui.painter()
        .galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, p.text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Bulut gibi yükselen çubuklar + yazı
fn logo(p: &egui::Painter, r: Rect, color: egui::Color32, name: bool) {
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
    if !name {
        return;
    }
    p.text(
        pos2(r.left() + 34.0, r.center().y),
        Align2::LEFT_CENTER,
        "RustCloud",
        theme::bold(17.0),
        color,
    );
}

/// Üst çubuk sekmesi: seçiliyse parlak yazı + altta çizgi (yumuşak temalarda vurgu renginde)
fn tab(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let p = theme::p();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::bold(14.0), p.header_text);
    let (r, resp) = ui.allocate_exact_size(vec2(galley.size().x + 28.0, 48.0), Sense::click());
    if active {
        let light_bar = theme::luma(theme::over(p.bg, p.header)) > 128.0;
        let shade = if light_bar { 14 } else { 70 };
        ui.painter()
            .rect_filled(r, 0.0, egui::Color32::from_black_alpha(shade));
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(r.left() + 6.0, r.bottom() - 2.0),
                pos2(r.right() - 6.0, r.bottom()),
            ),
            0.0,
            if p.classic { p.header_text } else { p.accent },
        );
    }
    let color = if active || resp.hovered() {
        p.header_text
    } else {
        p.header_sub
    };
    ui.painter()
        .galley_with_override_text_color(r.center() - galley.size() / 2.0, galley, color);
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
                super::widgets::popup_frame()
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
