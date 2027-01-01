//! Rust, app/quickadd.rs, tek tuşla listeye ekleme — "+" düğmesi, listeleri işaretlemeli seçici, sürükleyip bırakma rafı

use super::widgets::{self, one_line};
use super::{App, NoticeAct};
use crate::icons::{self, Icon};
use crate::local;
use crate::sc::Track;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Pos2, Rect, RichText, Sense, Ui};
use std::rc::Rc;

/// Parçayı listelere dağıtan küçük pencere
pub(super) struct Picker {
    pub track: Track,
    pub at: Pos2,
    pub name: String,
    /// açıldığı karede dışarı tıklanmış sayılmasın
    pub fresh: bool,
}

/// Sürüklenen parça ve nereden alındığı
#[derive(Clone)]
pub(super) struct Drag {
    pub track: Track,
    pub src: DragSrc,
    /// seçilenlerin hepsi (tek şarkıysa boş)
    pub more: Rc<Vec<Track>>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum DragSrc {
    /// arama, raf, sayfa…
    Other,
    /// sıradaki numara
    Queue(usize),
    /// yerel liste, parça numarası
    Local(u64, usize),
}

const PICKER_W: f32 = 290.0;

/// Sürüklenebilir satır/kart: dokunmatik ekranda sürüklemek listeyi kaydırmaya devam etsin
pub(super) fn drag_sense(ui: &Ui) -> Sense {
    if ui.input(|i| i.any_touches()) {
        Sense::click()
    } else {
        Sense::click_and_drag()
    }
}

impl App {
    /// "+" düğmesinin eklediği liste
    pub(super) fn quick_target(&self) -> Option<u64> {
        let l = &self.locals;
        // kendini yenileyen listeye elle eklenmez
        self.settings
            .quick_list
            .filter(|id| l.iter().any(|x| x.id == *id && x.rule.is_none()))
            .or_else(|| l.iter().find(|x| x.rule.is_none()).map(|x| x.id))
    }

    /// "+" ipucu: nereye ekleyeceğini söyler
    pub(super) fn quick_tip(&self, id: u64) -> String {
        if self.in_lists.contains(&id) {
            return t!(
                "Listende · tıkla: listeleri düzenle",
                "In your playlists · click to edit"
            )
            .to_owned();
        }
        match self
            .quick_target()
            .and_then(|q| self.locals.iter().find(|l| l.id == q))
        {
            Some(l) => tf!(
                "“{}” listesine ekle (sağ tık: başka liste)",
                "Add to “{}” (right-click for another)",
                l.name
            ),
            None => t!("Listeme ekle", "Add to my playlist").to_owned(),
        }
    }

    /// Tek tuş: hızlı listeye ekler. Hiç liste yoksa "Favorilerim" kendiliğinden açılır; parça zaten bir
    /// listedeyse seçici açılır.
    pub(super) fn quick_add(&mut self, t: Track) {
        if self.in_lists.contains(&t.id) {
            self.open_picker(t);
            return;
        }
        let id = match self.quick_target() {
            Some(id) => id,
            None => {
                let name = t!("Favorilerim", "My favourites").to_owned();
                let Some(id) = self.create_local(name, Vec::new()) else {
                    return;
                };
                self.settings.quick_list = Some(id);
                self.save_settings();
                id
            }
        };
        self.add_to_local(id, t);
    }

    /// Listeye ekle + "Geri al / Başka liste" bildirimi
    pub(super) fn add_to_local(&mut self, id: u64, t: Track) {
        let Some(l) = self.locals.iter_mut().find(|l| l.id == id) else {
            return;
        };
        let (name, offline) = (l.name.clone(), l.offline);
        if local::add_track(l, t.clone()) {
            self.save_locals();
            if offline {
                self.pin(vec![t.clone()]);
            }
            self.notify_with(
                tf!("“{}” listesine eklendi", "Added to “{}”", name),
                vec![
                    (
                        t!("Geri al", "Undo"),
                        NoticeAct::UndoAdd {
                            list: id,
                            track: t.id,
                        },
                    ),
                    (t!("Başka liste…", "Another list…"), NoticeAct::Pick(Box::new(t))),
                ],
            );
        } else {
            self.notify(tf!("Zaten “{}” listesinde", "Already in “{}”", name), false);
        }
    }

    pub(super) fn open_picker(&mut self, track: Track) {
        let screen = self.ctx.screen_rect();
        let at = self
            .ctx
            .input(|i| i.pointer.latest_pos())
            .unwrap_or(screen.center());
        self.picker = Some(Picker {
            track,
            at,
            name: String::new(),
            fresh: true,
        });
    }

    /// Listeleri işaretleyerek ekle/çıkar; altta yeni liste alanı
    pub(super) fn picker_window(&mut self, ctx: &egui::Context) {
        let Some(mut pk) = self.picker.take() else { return };
        let p = theme::p();
        let screen = ctx.screen_rect();
        let n = self.locals.iter().filter(|l| l.rule.is_none()).count();
        let h = 118.0 + n.min(8) as f32 * 38.0 + if n == 0 { 26.0 } else { 0.0 };
        // imlecin yanında, ekrandan taşmadan
        let x = (pk.at.x + 12.0).min(screen.right() - PICKER_W - 12.0).max(12.0);
        let y = if pk.at.y + h + 12.0 > screen.bottom() {
            (pk.at.y - h - 12.0).max(12.0)
        } else {
            pk.at.y + 12.0
        };
        let mut flip: Option<u64> = None;
        let mut star: Option<u64> = None;
        let mut create = false;
        let area = egui::Area::new(Id::new("list_picker"))
            .fixed_pos(pos2(x, y))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                widgets::popup_frame()
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(PICKER_W - 20.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let (hr, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
                        ui.painter().galley(
                            hr.min + vec2(6.0, 0.0),
                            one_line(
                                ui,
                                t!("Listelerim", "My playlists"),
                                theme::bold(14.0),
                                p.text,
                                hr.width() - 12.0,
                            ),
                            p.text,
                        );
                        ui.painter().galley(
                            hr.min + vec2(6.0, 18.0),
                            one_line(
                                ui,
                                pk.track.title(),
                                theme::regular(12.0),
                                p.secondary,
                                hr.width() - 12.0,
                            ),
                            p.secondary,
                        );
                        if n == 0 {
                            ui.label(
                                RichText::new(t!(
                                    "Henüz listen yok; aşağıdan aç.",
                                    "No playlists yet; make one below."
                                ))
                                .size(12.0)
                                .color(p.secondary),
                            );
                        }
                        let target = self.quick_target();
                        egui::ScrollArea::vertical()
                            .id_salt("picker_lists")
                            .max_height(8.0 * 38.0)
                            .show(ui, |ui| {
                                for l in self.locals.iter().filter(|l| l.rule.is_none()) {
                                    let has = l.tracks.iter().any(|t| t.id == pk.track.id);
                                    let (r, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 36.0),
                                        Sense::click(),
                                    );
                                    let hov = ui.rect_contains_pointer(r);
                                    if hov {
                                        ui.painter().rect_filled(r, theme::r(2.0, 8.0), p.surface);
                                    }
                                    let bx = Rect::from_center_size(
                                        pos2(r.left() + 16.0, r.center().y),
                                        vec2(18.0, 18.0),
                                    );
                                    if has {
                                        ui.painter().rect_filled(bx, 5.0, p.accent);
                                        icons::paint(ui.painter(), Icon::Check, bx.shrink(3.5), p.on_accent);
                                    } else {
                                        ui.painter().rect_stroke(
                                            bx,
                                            5.0,
                                            egui::Stroke::new(1.5_f32, p.faint),
                                        );
                                    }
                                    let is_target = target == Some(l.id);
                                    ui.painter().galley(
                                        pos2(r.left() + 36.0, r.center().y - 9.0),
                                        one_line(
                                            ui,
                                            &l.name,
                                            theme::regular(14.0),
                                            p.text,
                                            r.width() - 110.0,
                                        ),
                                        p.text,
                                    );
                                    ui.painter().text(
                                        pos2(r.right() - 34.0, r.center().y),
                                        Align2::RIGHT_CENTER,
                                        l.tracks.len().to_string(),
                                        theme::regular(12.0),
                                        p.secondary,
                                    );
                                    // hangi listenin "+" ile dolduğu
                                    if is_target || hov {
                                        let s = widgets::hit_icon(
                                            ui,
                                            Rect::from_center_size(
                                                pos2(r.right() - 16.0, r.center().y),
                                                vec2(24.0, 24.0),
                                            ),
                                            ui.id().with(("pk_star", l.id)),
                                            Icon::Bolt,
                                            if is_target { p.accent } else { p.faint },
                                            p.accent,
                                        )
                                        .on_hover_text(
                                            if is_target {
                                                t!("“+” düğmesi bu listeye ekler", "The “+” button adds here")
                                            } else {
                                                t!("“+” düğmesi buraya eklesin", "Make “+” add here")
                                            },
                                        );
                                        if s.clicked() {
                                            star = Some(l.id);
                                        }
                                    }
                                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        flip = Some(l.id);
                                    }
                                }
                            });
                        ui.add_space(6.0);
                        widgets::hrow(ui, 32.0, |ui| {
                            let edit = ui.add(
                                egui::TextEdit::singleline(&mut pk.name)
                                    .hint_text(t!("Yeni liste adı", "New playlist name"))
                                    .margin(vec2(8.0, 6.0))
                                    .desired_width(ui.available_width() - 84.0),
                            );
                            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let ok = !pk.name.trim().is_empty();
                            create = (ui
                                .add_enabled(
                                    ok,
                                    egui::Button::new(t!("Oluştur", "Create")).min_size(vec2(64.0, 28.0)),
                                )
                                .clicked()
                                || enter)
                                && ok;
                        });
                    });
            });
        if let Some(id) = star {
            self.settings.quick_list = Some(id);
            self.save_settings();
        }
        if let Some(id) = flip {
            let has = self
                .locals
                .iter()
                .any(|l| l.id == id && l.tracks.iter().any(|t| t.id == pk.track.id));
            if has {
                self.remove_from_local(id, pk.track.id);
            } else {
                self.add_to_local(id, pk.track.clone());
            }
        }
        if create {
            let name = std::mem::take(&mut pk.name);
            self.create_local(name, vec![pk.track.clone()]);
        }
        let outside = !pk.fresh
            && ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|q| !area.response.rect.contains(q));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        pk.fresh = false;
        // yeni liste oluşturulunca iş bitti; işaretlerken açık kalır
        if !outside && !esc && !create && self.picker.is_none() {
            self.picker = Some(pk);
        }
    }

    /// Kart ve satırlardaki "+ / ✓" düğmesi. `show`: imleç üstünde ya da sürekli görünsün.
    pub(super) fn add_button(&mut self, ui: &mut Ui, r: Rect, t: &Track, id: Id, on_cover: bool) -> bool {
        let p = theme::p();
        let has = self.in_lists.contains(&t.id);
        let resp = ui
            .interact(r, id, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if on_cover {
            let c = r.center();
            let rad = r.width() / 2.0;
            ui.painter().circle_filled(
                c,
                if resp.hovered() { rad + 1.0 } else { rad },
                if has {
                    p.accent
                } else {
                    Color32::from_black_alpha(190)
                },
            );
            icons::paint(
                ui.painter(),
                if has { Icon::Check } else { Icon::Plus },
                Rect::from_center_size(c, vec2(r.width() * 0.42, r.width() * 0.42)),
                if has { p.on_accent } else { Color32::WHITE },
            );
        } else {
            icons::paint(
                ui.painter(),
                if has { Icon::Check } else { Icon::Plus },
                Rect::from_center_size(r.center(), vec2(r.width() * 0.52, r.width() * 0.52)),
                if has || resp.hovered() { p.accent } else { p.text },
            );
        }
        let resp = resp.on_hover_text(self.quick_tip(t.id));
        if resp.clicked() {
            self.quick_add(t.clone());
        } else if resp.secondary_clicked() {
            self.open_picker(t.clone());
        }
        resp.hovered()
    }

    // ---------- sürükle-bırak

    /// Satır/kart sürüklenmeye başladıysa parçayı "ele al"
    pub(super) fn drag_source(&mut self, resp: &egui::Response, t: &Track, src: DragSrc) {
        self.peek_source(resp, t);
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.drag = Some(Drag {
                track: t.clone(),
                src,
                more: Rc::new(self.drag_selected(t.id)),
            });
        }
    }

    /// Sürüklerken: solda listelerin rafı, imlecin yanında parçanın adı; bırakınca ekle.
    /// Diğer paneller kendi bırakma alanlarını bundan önce işler (drag'i alıp None yapar).
    pub(super) fn drag_overlay(&mut self, ctx: &egui::Context) {
        let Some(d) = self.drag.clone() else { return };
        let (pos, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.any_down()));
        let Some(pos) = pos else {
            self.drag = None;
            return;
        };
        ctx.request_repaint();
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let p = theme::p();
        let screen = ctx.screen_rect();
        let mut drop: Option<Option<u64>> = None;
        // kendi listesinde sıra değiştirirken raf görünmesin; imleç sola yaklaşınca gelsin
        let reorder = !matches!(d.src, DragSrc::Other);
        if !reorder || pos.x < screen.left() + 150.0 {
            let n = self.locals.iter().filter(|l| l.rule.is_none()).count();
            let (w, row) = (250.0, 46.0);
            let h = (n as f32 + 1.0) * row + 56.0;
            let max_h = screen.height() - 160.0;
            let r = Rect::from_center_size(
                pos2(screen.left() + 16.0 + w / 2.0, screen.center().y),
                vec2(w, h.min(max_h)),
            );
            egui::Area::new(Id::new("drop_rail"))
                .fixed_pos(r.min)
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    ui.set_clip_rect(r.expand(40.0));
                    ui.painter().add(widgets::popup_frame().paint(r));
                    ui.painter().text(
                        r.min + vec2(18.0, 16.0),
                        Align2::LEFT_TOP,
                        t!("Listeye bırak", "Drop on a playlist"),
                        theme::bold(14.0),
                        p.text,
                    );
                    let fit = (((r.height() - 56.0) / row) as usize).saturating_sub(1);
                    let items = self
                        .locals
                        .iter()
                        .filter(|l| l.rule.is_none())
                        .take(fit)
                        .map(|l| {
                            let has = l.tracks.iter().any(|t| t.id == d.track.id);
                            (Some(l.id), l.name.clone(), has, l.art_url())
                        })
                        .chain(std::iter::once((
                            None,
                            t!("Yeni liste", "New playlist").to_owned(),
                            false,
                            None,
                        )))
                        .collect::<Vec<_>>();
                    for (k, (id, name, has, art)) in items.into_iter().enumerate() {
                        let rr = Rect::from_min_size(
                            pos2(r.left() + 8.0, r.top() + 46.0 + k as f32 * row),
                            vec2(w - 16.0, row - 4.0),
                        );
                        let over = rr.contains(pos);
                        if over {
                            ui.painter()
                                .rect_filled(rr, theme::r(3.0, 10.0), theme::fade(p.accent, 0.35));
                            drop = Some(id);
                        }
                        let ar = Rect::from_min_size(rr.min + vec2(6.0, 4.0), vec2(34.0, 34.0));
                        match id {
                            Some(id) => {
                                let tex = art.as_deref().and_then(|u| self.art_tex(u));
                                widgets::art(ui, ar, tex, id.wrapping_mul(7919), 0.0, false);
                            }
                            None => {
                                ui.painter().rect_filled(ar, theme::r(2.0, 8.0), p.surface_hi);
                                icons::paint(ui.painter(), Icon::Plus, ar.shrink(11.0), p.text);
                            }
                        }
                        ui.painter().galley(
                            pos2(ar.right() + 10.0, rr.center().y - 9.0),
                            one_line(ui, &name, theme::bold(13.0), p.text, rr.width() - 80.0),
                            p.text,
                        );
                        if has {
                            icons::paint(
                                ui.painter(),
                                Icon::Check,
                                Rect::from_center_size(
                                    pos2(rr.right() - 16.0, rr.center().y),
                                    vec2(12.0, 12.0),
                                ),
                                p.accent,
                            );
                        }
                    }
                });
        }
        // imlecin yanındaki etiket
        egui::Area::new(Id::new("drag_ghost"))
            .fixed_pos(pos + vec2(14.0, 10.0))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .show(ctx, |ui| {
                let name = match d.more.len() {
                    0 => d.track.title().to_owned(),
                    n => tf!("{} şarkı", "{} songs", n),
                };
                let g = one_line(ui, &name, theme::bold(13.0), p.text, 240.0);
                let r = Rect::from_min_size(ui.max_rect().min, g.size() + vec2(52.0, 16.0));
                ui.painter().add(widgets::popup_frame().paint(r));
                let ar = Rect::from_min_size(r.min + vec2(6.0, 4.0), vec2(26.0, 26.0));
                let tex = d.track.art_url("t67x67").and_then(|u| self.art_tex(&u));
                widgets::art(ui, ar, tex, d.track.id, 0.0, false);
                ui.painter().galley(
                    pos2(ar.right() + 10.0, r.center().y - g.size().y / 2.0),
                    g,
                    p.text,
                );
            });
        if !down {
            self.drag = None;
            match drop {
                Some(Some(id)) if d.more.len() > 1 => {
                    self.add_many(id, d.more.to_vec());
                    self.tidy.clear();
                }
                Some(Some(id)) => self.add_to_local(id, d.track),
                Some(None) => {
                    let one = || vec![d.track.clone()];
                    self.local_dialog = Some(super::LocalDialog::New {
                        name: String::new(),
                        tracks: if d.more.is_empty() { one() } else { d.more.to_vec() },
                    })
                }
                None => {}
            }
        }
    }
}
