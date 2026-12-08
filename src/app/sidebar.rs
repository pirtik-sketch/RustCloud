//! Rust, app/sidebar.rs, sol kitaplık — Ana Sayfa/Ara, Kitaplık başlığı + çipler, liste, altta büyük kapak

use super::widgets::{self, one_line};
use super::{App, SideKey};
use crate::icons::{self, Icon};
use crate::sc::{Entry, EntryKind, Library};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Frame, Margin, Rect, RichText, Sense};

const ROW_H: f32 = 64.0;
const ART: f32 = 48.0;

enum Click {
    Home,
    Search,
    Likes,
    Feed,
    Entry(Entry),
    Lib(Library),
    Login,
}

impl App {
    pub(super) fn sidebar(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let mut click: Option<Click> = None;
        egui::SidePanel::left("sidebar")
            .exact_width(290.0)
            .resizable(false)
            .frame(Frame::none().fill(p.sidebar).inner_margin(Margin::same(8.0)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
                // üst kart: Ana Sayfa / Ara
                Frame::none().fill(p.bg).rounding(8.0).inner_margin(Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let home_sel = self.page.side == Some(SideKey::Home);
                    if nav_item(ui, Icon::Home, t!("Ana Sayfa", "Home"), home_sel).clicked() {
                        click = Some(Click::Home);
                    }
                    let search_sel = self.page.side == Some(SideKey::Search);
                    if nav_item(ui, Icon::Search, t!("Ara", "Search"), search_sel).clicked() {
                        click = Some(Click::Search);
                    }
                });

                // kitaplık kartı
                Frame::none().fill(p.bg).rounding(8.0).inner_margin(Margin::symmetric(8.0, 10.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_height(ui.available_height());
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                        icons::paint(ui.painter(), Icon::Library, r.shrink(3.0), p.secondary);
                        ui.add_space(6.0);
                        ui.label(RichText::new(t!("Kitaplık", "Your Library")).font(theme::bold(15.0)).color(p.secondary));
                    });
                    ui.add_space(4.0);

                    if self.me.is_none() {
                        Frame::none().fill(p.surface).rounding(8.0).inner_margin(Margin::same(14.0)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(t!("Kitaplığını gör", "See your library")).font(theme::bold(15.0)).color(p.text));
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(t!(
                                    "Beğenilerini, playlist'lerini ve takip ettiklerini görmek için giriş yap.",
                                    "Sign in to see your likes, playlists and the people you follow."
                                ))
                                .size(13.0)
                                .color(p.secondary),
                            );
                            ui.add_space(8.0);
                            if self.login_busy {
                                ui.spinner();
                            } else if widgets::pill(ui, t!("Giriş yap", "Sign in"), true).clicked() {
                                click = Some(Click::Login);
                            }
                        });
                        return;
                    }

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.add_space(4.0);
                        if widgets::chip(ui, t!("Çalma listeleri", "Playlists"), self.sidebar_tab == 0).clicked() {
                            self.sidebar_tab = 0;
                        }
                        if widgets::chip(ui, t!("Sanatçılar", "Artists"), self.sidebar_tab == 1).clicked() {
                            self.sidebar_tab = 1;
                        }
                    });
                    ui.add_space(4.0);

                    let big_art = self.settings.sidebar_art && self.current().is_some();
                    let art_h = if big_art { ui.available_width() + 8.0 } else { 0.0 };
                    let list_h = (ui.available_height() - art_h).max(ROW_H);
                    let entries: Vec<Entry> =
                        if self.sidebar_tab == 0 { self.lib_playlists.clone() } else { self.lib_artists.clone() };
                    egui::ScrollArea::vertical().id_salt("side_list").max_height(list_h).auto_shrink(false).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if self.sidebar_tab == 0 {
                            if self.pinned_row(ui, Icon::Heart, t!("Beğenilenler", "Liked tracks"), SideKey::Likes, self.liked.len()) {
                                click = Some(Click::Likes);
                            }
                            if self.pinned_row(ui, Icon::Feed, t!("Akış", "Feed"), SideKey::Feed, usize::MAX) {
                                click = Some(Click::Feed);
                            }
                        } else if self.pinned_row(ui, Icon::Feed, t!("Takipçiler", "Followers"), SideKey::Lib(Library::Followers), usize::MAX) {
                            click = Some(Click::Lib(Library::Followers));
                        }
                        for e in entries {
                            if self.entry_side_row(ui, &e) {
                                click = Some(Click::Entry(e));
                            }
                        }
                    });

                    if big_art {
                        let url = self.current().and_then(|t| t.art_url("t500x500"));
                        let seed = self.current_id().unwrap_or(0);
                        let tex = url.as_deref().and_then(|u| self.art_tex(u));
                        let w = ui.available_width();
                        let (r, resp) = ui.allocate_exact_size(vec2(w, w), Sense::click());
                        widgets::art(ui, r, tex, seed, 8.0, false);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.open_visualizer();
                        }
                    }
                });
            });

        match click {
            Some(Click::Home) => self.go_home(),
            Some(Click::Search) => {
                self.focus_search = true;
                self.go_home();
                self.page.side = Some(SideKey::Search);
            }
            Some(Click::Likes) => self.open_library(Library::Likes),
            Some(Click::Feed) => self.open_library(Library::Feed),
            Some(Click::Lib(l)) => self.open_library(l),
            Some(Click::Entry(e)) => self.open_entry(e),
            Some(Click::Login) => self.login_open = true,
            None => {}
        }
    }

    fn pinned_row(&mut self, ui: &mut egui::Ui, icon: Icon, title: &str, key: SideKey, count: usize) -> bool {
        let p = theme::p();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        let selected = self.page.side == Some(key);
        if selected || resp.hovered() {
            ui.painter().rect_filled(
                rect,
                6.0,
                if selected {
                    p.surface
                } else {
                    theme::mix(p.bg, p.surface, 0.6)
                },
            );
        }
        let art = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.center().y - ART / 2.0),
            vec2(ART, ART),
        );
        widgets::special_art(ui.painter(), art, icon, 4.0);
        let tx = art.right() + 12.0;
        let w = rect.right() - tx - 8.0;
        let color = if self.current().is_some() && selected {
            p.accent
        } else {
            p.text
        };
        ui.painter().galley(
            pos2(tx, rect.center().y - 18.0),
            one_line(ui, title, theme::regular(15.0), color, w),
            color,
        );
        let sub = if count == usize::MAX {
            t!("Çalma listesi", "Playlist").to_owned()
        } else {
            tf!("Çalma listesi • {} parça", "Playlist • {} tracks", count)
        };
        ui.painter().galley(
            pos2(tx, rect.center().y + 2.0),
            one_line(ui, &sub, theme::regular(13.0), p.secondary, w),
            p.secondary,
        );
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    fn entry_side_row(&mut self, ui: &mut egui::Ui, e: &Entry) -> bool {
        let p = theme::p();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let id = super::entry_id(e);
        let selected = self.page.side == Some(SideKey::Entry(id));
        if selected || resp.hovered() {
            ui.painter().rect_filled(
                rect,
                6.0,
                if selected {
                    p.surface
                } else {
                    theme::mix(p.bg, p.surface, 0.6)
                },
            );
        }
        let round = matches!(e.kind, EntryKind::User(_));
        let tex = e.art_url.as_deref().and_then(|u| self.art_tex(u));
        let art = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.center().y - ART / 2.0),
            vec2(ART, ART),
        );
        widgets::art(ui, art, tex, id, 4.0, round);
        let tx = art.right() + 12.0;
        let w = rect.right() - tx - 8.0;
        ui.painter().galley(
            pos2(tx, rect.center().y - 18.0),
            one_line(ui, &e.title, theme::regular(15.0), p.text, w),
            p.text,
        );
        let sub = if round {
            t!("Sanatçı", "Artist").to_owned()
        } else {
            tf!("Çalma Listesi • {}", "Playlist • {}", e.subtitle)
        };
        ui.painter().galley(
            pos2(tx, rect.center().y + 2.0),
            one_line(ui, &sub, theme::regular(13.0), p.secondary, w),
            p.secondary,
        );
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}

fn nav_item(ui: &mut egui::Ui, icon: Icon, text: &str, selected: bool) -> egui::Response {
    let p = theme::p();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    let color = if selected || resp.hovered() {
        p.text
    } else {
        p.secondary
    };
    let ir = Rect::from_min_size(pos2(rect.left() + 4.0, rect.center().y - 12.0), vec2(24.0, 24.0));
    icons::paint(ui.painter(), icon, ir.shrink(2.0), color);
    ui.painter().text(
        pos2(ir.right() + 18.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        theme::bold(15.0),
        color,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
