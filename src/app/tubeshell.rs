//! Rust, app/tubeshell.rs, YouTube kısmının kabuğu — solda kenar çubuğu (sayfalar ve listelerin), üstte geniş arama,
//! altta ilerlemesi üst kenarında duran çalar. SoundCloud kısmı kendi düzeninde kalır (header.rs, playerbar.rs).

use super::header::{self, HAct};
use super::library::tab_name;
use super::tube::At;
use super::widgets::{self, one_line};
use super::{App, LibTab, LocalDialog, View};
use crate::icons::{self, Icon};
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Frame, Layout, Rect, Sense, Stroke, Vec2};
use std::sync::atomic::Ordering::Relaxed;

const SIDE: f32 = 224.0;
const SIDE_SLIM: f32 = 68.0;
/// Bundan dar pencerede kenar çubuğu hep dardır
const ROOMY: f32 = 980.0;
const HEAD: f32 = 56.0;
const ROW: f32 = 40.0;

enum Go {
    Home,
    Explore,
    Library,
    Jam,
    Likes,
    History,
    List(u64),
    Play(u64),
    New,
    Settings,
    Slim,
}

impl App {
    // ---------- kenar çubuğu

    pub(super) fn tube_side(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let narrow = ctx.screen_rect().width() < ROOMY;
        let slim = self.settings.tube_slim || narrow;
        let mut go = None;
        egui::SidePanel::left("tube_side")
            .exact_width(if slim { SIDE_SLIM } else { SIDE })
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::none().fill(p.header))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let edge = Stroke::new(1.0_f32, p.outline);
                ui.painter().vline(full.right() - 0.5, full.y_range(), edge);
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                self.side_top(ui, slim, narrow, &mut go);
                let at = self.tube_at().cloned();
                let here = self.page.view;
                let pages = [
                    (
                        Icon::Home,
                        t!("Ana Sayfa", "Home"),
                        matches!(at, Some(At::Home(_))),
                        Go::Home,
                    ),
                    (
                        Icon::Sparkle,
                        t!("Keşfet", "Explore"),
                        at == Some(At::Explore),
                        Go::Explore,
                    ),
                    (
                        Icon::Library,
                        t!("Kitaplık", "Library"),
                        here == View::Library,
                        Go::Library,
                    ),
                    (
                        Icon::People,
                        t!("Birlikte dinle", "Listen together"),
                        self.jam.active(),
                        Go::Jam,
                    ),
                ];
                for (icon, name, on, to) in pages {
                    if side_row(ui, slim, icon, name, on).clicked() {
                        go = Some(to);
                    }
                }
                ui.add_space(8.0);
                let (line, _) = ui.allocate_exact_size(vec2(full.width(), 1.0), Sense::hover());
                ui.painter()
                    .hline(line.shrink2(vec2(12.0, 0.0)).x_range(), line.center().y, edge);
                ui.add_space(8.0);
                let foot = ROW + 14.0;
                let room = Rect::from_min_max(
                    pos2(full.left(), ui.cursor().top()),
                    pos2(full.right(), full.bottom() - foot),
                );
                let mut lists = ui.new_child(egui::UiBuilder::new().max_rect(room));
                self.side_lists(&mut lists, slim, &mut go);
                let low = Rect::from_min_max(pos2(full.left(), full.bottom() - foot + 6.0), full.max);
                let mut low = ui.new_child(egui::UiBuilder::new().max_rect(low));
                let on = here == View::Settings;
                if side_row(&mut low, slim, Icon::Gear, t!("Ayarlar", "Settings"), on).clicked() {
                    go = Some(Go::Settings);
                }
            });
        match go {
            Some(Go::Home) => self.open_tube_home(),
            Some(Go::Explore) => self.open_tube_explore(),
            Some(Go::Library) => self.open_lib_tab(LibTab::Overview),
            Some(Go::Jam) => self.jam.open = !self.jam.open,
            Some(Go::Likes) => self.open_lib_tab(LibTab::Likes),
            Some(Go::History) => self.open_lib_tab(LibTab::History),
            Some(Go::List(id)) => self.open_local(id),
            Some(Go::Play(id)) => {
                let (list, from) = (self.list_tracks(id), self.origin_list(id));
                self.play_list_from(list, 0, from);
            }
            Some(Go::New) => {
                self.local_dialog = Some(LocalDialog::New {
                    name: String::new(),
                    tracks: Vec::new(),
                })
            }
            Some(Go::Settings) => self.open_settings(),
            Some(Go::Slim) => {
                self.settings.tube_slim = !self.settings.tube_slim;
                self.save_settings();
            }
            None => {}
        }
    }

    /// Kenar çubuğunun başı: daraltma düğmesi ve logo
    fn side_top(&mut self, ui: &mut egui::Ui, slim: bool, narrow: bool, go: &mut Option<Go>) {
        let p = theme::p();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD), Sense::hover());
        let mut x = r.left() + 34.0;
        if !narrow {
            let b = Rect::from_center_size(pos2(x, r.center().y), vec2(34.0, 34.0));
            let tip = if slim {
                t!("Kenar çubuğunu genişlet", "Widen the sidebar")
            } else {
                t!("Kenar çubuğunu daralt", "Narrow the sidebar")
            };
            let id = ui.id().with("side_slim");
            let menu = widgets::hit_icon(ui, b, id, Icon::Menu, p.header_sub, p.header_text);
            if menu.on_hover_text(tip).clicked() {
                *go = Some(Go::Slim);
            }
            x = b.right() + 10.0;
        }
        if slim && !narrow {
            return;
        }
        let w = if slim { 34.0 } else { 132.0 };
        let at = pos2(if slim { r.center().x - 15.0 } else { x }, r.top());
        let l = Rect::from_min_size(at, vec2(w, r.height()));
        header::logo(ui.painter(), l, p.header_text, !slim);
        let home = ui.interact(l, ui.id().with("side_logo"), Sense::click());
        if home.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *go = Some(Go::Home);
        }
    }

    /// Beğeniler, geçmiş ve kendi listelerin
    fn side_lists(&mut self, ui: &mut egui::Ui, slim: bool, go: &mut Option<Go>) {
        let p = theme::p();
        if !slim {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
            let at = pos2(r.left() + 22.0, r.center().y);
            let head = t!("Listelerin", "Your playlists");
            ui.painter()
                .text(at, Align2::LEFT_CENTER, head, theme::bold(12.5), p.header_sub);
            let plus = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), vec2(26.0, 26.0));
            let id = ui.id().with("side_new");
            if widgets::hit_icon(ui, plus, id, Icon::Plus, p.header_sub, p.header_text)
                .on_hover_text(t!("Yeni liste", "New playlist"))
                .clicked()
            {
                *go = Some(Go::New);
            }
        }
        let rows: Vec<(u64, String, usize, Option<String>)> = self
            .locals
            .iter()
            .map(|l| (l.id, l.name.clone(), l.tracks.len(), l.art_url()))
            .collect();
        egui::ScrollArea::vertical()
            .id_salt("side_lists")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                let lib = (self.page.view == View::Library).then_some(self.page.lib_tab);
                let fixed = [
                    (Icon::Heart, LibTab::Likes, self.likes.len(), Go::Likes),
                    (Icon::Clock, LibTab::History, self.history.len(), Go::History),
                ];
                for (icon, tab, n, to) in fixed {
                    let (art, resp) = list_row(ui, slim, tab_name(tab), n, lib == Some(tab));
                    ui.painter()
                        .rect_filled(art, theme::r(2.0, 7.0), p.accent.gamma_multiply(0.22));
                    icons::paint(ui.painter(), icon, art.shrink(10.0), p.accent);
                    if resp.clicked() {
                        *go = Some(to);
                    }
                }
                for (id, name, n, url) in rows {
                    let on = self.page.local == Some(id);
                    let (art, resp) = list_row(ui, slim, &name, n, on);
                    if !ui.is_rect_visible(art) {
                        continue;
                    }
                    let tex = url.as_deref().and_then(|u| self.art_tex(u));
                    widgets::art(ui, art, tex, id.wrapping_mul(7919), 0.0, false);
                    let play = ui.interact(art, ui.id().with(("side_play", id)), Sense::click());
                    if n > 0 && play.hovered() {
                        let rad = widgets::art_radius(art, 0.0);
                        ui.painter().rect_filled(art, rad, Color32::from_black_alpha(130));
                        icons::paint(ui.painter(), Icon::Play, art.shrink(11.0), Color32::WHITE);
                    }
                    if play.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *go = Some(if n > 0 { Go::Play(id) } else { Go::List(id) });
                    } else if resp.clicked() {
                        *go = Some(Go::List(id));
                    }
                }
            });
    }

    // ---------- üst çubuk

    pub(super) fn tube_head(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let mut act: Option<HAct> = None;
        let mut refresh = false;
        egui::TopBottomPanel::top("tube_head")
            .exact_height(HEAD)
            .show_separator_line(false)
            .frame(Frame::none().fill(p.header))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let (n, h) = (p.header_sub, p.header_text);
                let faint = p.header_sub.gamma_multiply(0.4);
                let w = full.width();
                // dar pencerede sırayla: geçişin yazıları, sonra küçük düğmeler eksilir
                let (short, few) = (w < 860.0, w < 680.0);
                let mut right = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(full.shrink2(vec2(12.0, 0.0)))
                        .layout(Layout::right_to_left(Align::Center)),
                );
                let r = &mut right;
                r.spacing_mut().item_spacing.x = 4.0;
                if let Some(a) = self.profile_menu(r) {
                    act = Some(a);
                }
                if !few {
                    if icons::button_colored(r, Icon::Mini, 34.0, n, h)
                        .on_hover_text(t!("Mini oynatıcı (Ctrl+M)", "Mini player (Ctrl+M)"))
                        .clicked()
                    {
                        act = Some(HAct::Mini);
                    }
                    let c = if self.phone_on() { p.accent } else { n };
                    if icons::button_colored(r, Icon::Phone, 34.0, c, h)
                        .on_hover_text(t!(
                            "Telefondan kumanda ve parti modu",
                            "Phone remote and party mode"
                        ))
                        .clicked()
                    {
                        act = Some(HAct::Phone);
                    }
                }
                r.add_space(6.0);
                self.tube_switch(r, short);
                if let Some(label) = self.update_label(true).filter(|_| !few) {
                    r.add_space(6.0);
                    if widgets::pill(r, &label, true).clicked() {
                        self.start_update();
                    }
                }
                let end = r.min_rect().left();
                let mut left = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_max(
                            pos2(full.left() + 12.0, full.top()),
                            pos2(end - 14.0, full.bottom()),
                        ))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let l = &mut left;
                l.spacing_mut().item_spacing.x = 0.0;
                let back = !self.back_stack.is_empty();
                let fwd = !self.fwd_stack.is_empty();
                let steps = [
                    (
                        Icon::Back,
                        back,
                        t!("Geri (Alt+← ya da fare)", "Back (Alt+← or mouse)"),
                    ),
                    (
                        Icon::Forward,
                        fwd,
                        t!("İleri (Alt+→ ya da fare)", "Forward (Alt+→ or mouse)"),
                    ),
                ];
                for (icon, ok, tip) in steps {
                    let (c, over) = if ok { (n, h) } else { (faint, faint) };
                    let b = icons::button_colored(l, icon, 32.0, c, over).on_hover_text(tip);
                    if b.clicked() && ok {
                        act = Some(if icon == Icon::Back {
                            HAct::Back
                        } else {
                            HAct::Forward
                        });
                    }
                }
                if !few
                    && icons::button_colored(l, Icon::Refresh, 32.0, n, h)
                        .on_hover_text(t!("Yenile (F5)", "Refresh (F5)"))
                        .clicked()
                {
                    refresh = true;
                }
                l.add_space(10.0);
                let hear = if few { 0.0 } else { 40.0 };
                let sw = (l.available_width() - hear).clamp(90.0, 520.0);
                let field = l.cursor().left();
                self.search_box(l, sw);
                if !few {
                    let at = pos2(field + sw + 24.0, full.center().y);
                    let b = Rect::from_center_size(at, vec2(34.0, 34.0));
                    let id = l.id().with("tube_hear");
                    if widgets::hit_icon(l, b, id, Icon::Hear, n, h)
                        .on_hover_text(t!("Bu çalan ne?", "What's playing?"))
                        .clicked()
                    {
                        self.open_ears();
                    }
                }
            });
        if refresh {
            self.refresh_page();
        }
        self.header_act(act);
    }

    // ---------- alt çubuk

    pub(super) fn tube_bar(&mut self, ctx: &egui::Context, a: f32) {
        let p = theme::p();
        egui::TopBottomPanel::bottom("player_bar")
            .exact_height(super::playerbar::bar_h())
            .show_separator_line(false)
            .frame(Frame::none().fill(theme::fade(p.bar, a)))
            .show(ctx, |ui| {
                ui.multiply_opacity(a);
                let full = ui.max_rect();
                let r = full.shrink2(vec2(16.0, 0.0));
                let wide = r.width() > 1180.0;
                let tools_w = self.tools_width(wide);
                let (up, ctl) = (34.0, theme::r(176.0, 204.0));
                let tools = Rect::from_min_max(
                    pos2(r.right() - up - tools_w, r.top()),
                    pos2(r.right() - up, r.bottom()),
                );
                let clock = if r.width() > 860.0 { 96.0 } else { 0.0 };
                // düğmeler ortada; sağdaki araçlar sığmıyorsa biraz sola kayar
                let most = tools.left() - clock - ctl / 2.0 - 8.0;
                let mid = full.center().x.min(most);
                let controls = Rect::from_center_size(pos2(mid, r.center().y), vec2(ctl, r.height()));
                let info = Rect::from_min_max(
                    r.min,
                    pos2((controls.left() - 12.0).min(r.left() + 420.0), r.bottom()),
                );
                self.bar_info(ui, info, r.width() > 1000.0);
                self.bar_controls(ui, controls);
                self.bar_tools(ui, tools, wide);
                let dur = self.current().map_or(0, |t| t.duration_ms());
                if clock > 0.0 && dur > 0 {
                    let text = format!("{} / {}", fmt_time(self.pos_ms()), fmt_time(dur));
                    let at = pos2(tools.left() - 6.0, r.center().y);
                    ui.painter()
                        .text(at, Align2::RIGHT_CENTER, text, theme::regular(12.0), p.secondary);
                }
                let b = Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(30.0, 30.0));
                let icon = if self.now.open { Icon::Chevron } else { Icon::Up };
                let id = ui.id().with("tube_up");
                if widgets::hit_icon(ui, b, id, icon, p.text, p.accent)
                    .on_hover_text(t!("Şimdi çalan ekranı (Ctrl+P)", "Now playing screen (Ctrl+P)"))
                    .clicked()
                {
                    self.toggle_now();
                }
                self.tube_line(ui, full, dur);
            });
    }

    /// Çubuğun üst kenarındaki ilerleme: tıkla ya da sürükle sar, tekerlek ±5 sn, sağ tık A-B tekrar
    fn tube_line(&mut self, ui: &mut egui::Ui, full: Rect, dur: u64) {
        let p = theme::p();
        let hit = Rect::from_min_size(full.min, vec2(full.width(), 9.0));
        let resp = ui.interact(hit, ui.id().with("tube_line"), Sense::click_and_drag());
        let live = dur > 0;
        let busy = live && (resp.hovered() || resp.dragged());
        let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
        let aim = pointer.map(|pp| ((pp.x - full.left()) / full.width()).clamp(0.0, 1.0));
        let pos = self.pos_ms();
        let mut f = (pos as f32 / dur.max(1) as f32).clamp(0.0, 1.0);
        if let (Some(to), true) = (aim, live) {
            if resp.dragged_by(egui::PointerButton::Primary) {
                f = to;
            }
            if resp.clicked() || resp.drag_stopped_by(egui::PointerButton::Primary) {
                self.seek_frac(to);
                f = to;
            }
        }
        if busy {
            let wheel = ui.input(|i| i.raw_scroll_delta.y);
            if wheel != 0.0 {
                self.seek_rel(5000 * wheel.signum() as i64);
            }
        }
        let tall = if busy { 5.0 } else { 3.0 };
        let x = |v: f32| full.left() + v * full.width();
        let part = |a: f32, b: f32| Rect::from_min_max(pos2(x(a), full.top()), pos2(x(b), full.top() + tall));
        ui.painter().rect_filled(part(0.0, 1.0), 0.0, p.outline);
        if self.loading {
            let got = self.load_progress.load(Relaxed) as f32 / 1000.0;
            ui.painter().rect_filled(part(0.0, got), 0.0, p.faint);
        }
        if !live {
            return;
        }
        ui.painter().rect_filled(part(0.0, f), 0.0, p.accent);
        let ab = self.pstat.ab.filter(|_| self.pstat.gen == self.gen);
        let spots = match (ab, self.loop_a) {
            (Some((a, b)), _) => vec![a.as_millis() as u64, b.as_millis() as u64],
            (None, Some(a)) => vec![a],
            _ => Vec::new(),
        };
        for ms in spots {
            let c = pos2(x((ms as f32 / dur as f32).clamp(0.0, 1.0)), full.top() + 4.0);
            ui.painter()
                .rect_filled(Rect::from_center_size(c, vec2(2.0, 8.0)), 0.0, p.text);
        }
        if busy {
            ui.painter()
                .circle_filled(pos2(x(f), full.top() + 3.0), 6.0, p.accent);
        }
        if let Some(to) = aim.filter(|_| resp.hovered() && !resp.dragged()) {
            self.timeline_tip(ui.ctx(), hit, x(to), (to * dur as f32) as u64, dur);
        }
        let key = egui::Id::new("loop_at");
        if resp.secondary_clicked() {
            let ms = aim.map_or(pos, |f| (f * dur as f32) as u64);
            ui.data_mut(|d| d.insert_temp(key, ms));
        }
        let ms = ui.data(|d| d.get_temp(key)).unwrap_or(pos);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .context_menu(|ui| self.loop_menu(ui, ms));
    }
}

fn side_space(ui: &mut egui::Ui, h: f32) -> (Rect, egui::Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let inner = r.shrink2(vec2(10.0, 0.0));
    (inner, resp.on_hover_cursor(egui::CursorIcon::PointingHand))
}

fn side_back(ui: &egui::Ui, r: Rect, on: bool, resp: &egui::Response) {
    let p = theme::p();
    if on || resp.hovered() {
        let c = p.header_text.gamma_multiply(if on { 0.13 } else { 0.07 });
        ui.painter().rect_filled(r, theme::r(3.0, 10.0), c);
    }
}

/// Sayfa satırı; dar çubukta yalnızca simge
fn side_row(ui: &mut egui::Ui, slim: bool, icon: Icon, name: &str, on: bool) -> egui::Response {
    let p = theme::p();
    let (r, resp) = side_space(ui, ROW);
    side_back(ui, r, on, &resp);
    let c = if on || resp.hovered() {
        p.header_text
    } else {
        p.header_sub
    };
    let x = if slim { r.center().x } else { r.left() + 22.0 };
    let at = Rect::from_center_size(pos2(x, r.center().y), Vec2::splat(16.0));
    icons::paint(ui.painter(), icon, at, if on { p.accent } else { c });
    if slim {
        return resp.on_hover_text(name);
    }
    let g = one_line(ui, name, theme::bold(14.0), c, r.width() - 54.0);
    let at = pos2(r.left() + 44.0, r.center().y - g.size().y / 2.0);
    ui.painter().galley(at, g, c);
    resp
}

/// Liste satırı → (kapağın yeri, satır)
fn list_row(ui: &mut egui::Ui, slim: bool, name: &str, n: usize, on: bool) -> (Rect, egui::Response) {
    let p = theme::p();
    let (r, resp) = side_space(ui, 48.0);
    side_back(ui, r, on, &resp);
    let side = 36.0;
    let x = if slim {
        r.center().x - side / 2.0
    } else {
        r.left() + 6.0
    };
    let art = Rect::from_min_size(pos2(x, r.center().y - side / 2.0), Vec2::splat(side));
    if slim {
        return (art, resp.on_hover_text(name));
    }
    let w = r.right() - art.right() - 20.0;
    let g = one_line(ui, name, theme::bold(13.0), p.header_text, w);
    ui.painter()
        .galley(pos2(art.right() + 10.0, r.center().y - 17.0), g, p.header_text);
    let sub = tf!("{} şarkı", "{} songs", n);
    let g = one_line(ui, &sub, theme::regular(12.0), p.header_sub, w);
    ui.painter()
        .galley(pos2(art.right() + 10.0, r.center().y + 1.0), g, p.header_sub);
    (art, resp)
}
