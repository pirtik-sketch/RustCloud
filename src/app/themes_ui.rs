//! Rust, app/themes_ui.rs, tema galerisi — her temanın küçük bir pencere önizlemesi; kendi temanı yapma penceresi ve
//! paylaşım kodu

use super::{widgets, App};
use crate::ambient;
use crate::icons::{self, Icon};
use crate::scene::{self, Scene};
use crate::theme::{self, Behind, Palette};
use crate::themes::{self, Group, MyTheme, THEMES};
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Rounding, Sense, Stroke};

const CARD_W: f32 = 138.0;
const PREVIEW_H: f32 = 84.0;
const CARD_H: f32 = PREVIEW_H + 28.0;
const GAP: f32 = 12.0;

/// Açık tema düzenleyicisi. Değişiklikler anında bütün uygulamada görünür.
pub(super) struct ThemeEditor {
    id: u64,
    /// vazgeçilirse geri konacak hali; yeni temada yok (silinir)
    before: Option<MyTheme>,
    /// açılmadan önce seçili olan görünüm ve vurgu
    look: String,
    accent: u32,
}

enum Edit {
    Keep,
    Done,
    Cancel,
}

/// Kartta istenen iş
enum Pick {
    Use(String),
    Edit(u64),
    Copy(u64),
    Delete(u64),
}

/// Küçücük bir RustCloud penceresi: üst çubuk, kapaklar, dalga formu, çal düğmesi
fn preview(pt: &egui::Painter, r: Rect, pal: &Palette, rad: f32) {
    let k = if pal.classic {
        0.0
    } else {
        // küçük alanda ışıklar biraz daha belirgin olsun
        theme::glow_strength(pal.dark) * 1.5
    };
    widgets::shaded(pt, r, rad, |u, v| {
        ambient::glow_at(pal.bg, &pal.glow, u, v, 0.0, k)
    });
    let line = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        pt.rect_filled(Rect::from_min_size(pos2(x, y), vec2(w, h)), h / 2.0, c);
    };
    let (l, t) = (r.left(), r.top());
    // üst çubuk
    let head = Rect::from_min_size(r.min, vec2(r.width(), 13.0));
    let top = Rounding {
        nw: rad,
        ne: rad,
        ..Rounding::ZERO
    };
    pt.rect_filled(head, top, pal.header);
    pt.circle_filled(pos2(l + 9.0, head.center().y), 2.4, pal.accent);
    line(l + 16.0, head.center().y - 1.2, 11.0, 2.4, pal.header_text);
    line(l + 31.0, head.center().y - 1.2, 9.0, 2.4, pal.header_sub);
    line(
        l + 48.0,
        head.center().y - 3.0,
        r.width() * 0.38,
        6.0,
        pal.header_field,
    );
    // başlık ve kapaklar
    line(l + 9.0, t + 20.0, 34.0, 3.6, pal.text);
    let art = 20.0;
    for n in 0..3 {
        let x = l + 9.0 + n as f32 * (art + 6.0);
        let q = Rect::from_min_size(pos2(x, t + 28.0), vec2(art, art));
        let (a, b) = (pal.glow[n], pal.glow[(n + 1) % 3]);
        let plain = pal.classic || a == b;
        let a = if plain {
            theme::mix(pal.accent, pal.bg, 0.25 * n as f32)
        } else {
            a
        };
        let b = if plain {
            theme::mix(pal.accent, pal.bg, 0.55)
        } else {
            b
        };
        widgets::shaded(pt, q, (rad * 0.35).min(4.0), |u, v| {
            theme::mix(a, b, (u + v) / 2.0)
        });
        line(x, t + 51.0, art * 0.85, 2.2, pal.text);
        line(x, t + 55.4, art * 0.55, 2.0, pal.secondary);
    }
    // sağ sütun: iki satırlık kart
    let side = Rect::from_min_max(pos2(r.right() - 42.0, t + 20.0), pos2(r.right() - 8.0, t + 57.0));
    pt.rect_filled(side, (rad * 0.4).min(4.0), pal.card);
    for n in 0..3 {
        let y = side.top() + 6.0 + n as f32 * 10.5;
        pt.circle_filled(pos2(side.left() + 6.0, y + 1.5), 3.0, pal.surface_hi);
        line(side.left() + 12.0, y - 0.6, 16.0, 2.0, pal.text);
        line(side.left() + 12.0, y + 3.0, 10.0, 1.8, pal.faint);
    }
    // alt çubuk
    let bar = Rect::from_min_max(pos2(l, r.bottom() - 19.0), r.max);
    let bottom = Rounding {
        sw: rad,
        se: rad,
        ..Rounding::ZERO
    };
    pt.rect_filled(bar, bottom, pal.bar);
    let c = pos2(l + 13.0, bar.center().y);
    pt.circle_filled(c, 5.2, pal.accent);
    pt.add(egui::Shape::convex_polygon(
        vec![c + vec2(-1.5, -2.4), c + vec2(2.5, 0.0), c + vec2(-1.5, 2.4)],
        pal.on_accent,
        Stroke::NONE,
    ));
    let (x0, x1) = (l + 24.0, r.right() - 30.0);
    let n = ((x1 - x0) / 3.0) as usize;
    for i in 0..n {
        let v = 0.35 + 0.65 * ((i as f32 * 0.55).sin() * (i as f32 * 0.21 + 0.6).cos()).abs();
        let h = 9.0 * v;
        let x = x0 + i as f32 * 3.0;
        let on = i * 5 < n * 2;
        let q = Rect::from_center_size(pos2(x, bar.center().y), vec2(1.7, h));
        pt.rect_filled(q, 0.8, if on { pal.accent } else { pal.faint });
    }
    line(r.right() - 24.0, bar.center().y - 1.0, 14.0, 2.0, pal.secondary);
}

impl App {
    /// Tema kartları: grup grup, küçük önizleme + ad
    pub(super) fn theme_gallery(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let mut pick = None;
        let head = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(8.0);
            ui.label(RichText::new(text).font(theme::bold(12.0)).color(p.secondary));
            ui.add_space(4.0);
        };
        for (group, title) in [
            (Group::Own, t!("RustCloud temaları", "RustCloud themes")),
            (Group::Famous, t!("Bilinen paletler", "Well-known palettes")),
        ] {
            head(ui, title);
            let list: Vec<(String, String, bool)> = THEMES
                .iter()
                .filter(|t| t.group == group)
                .map(|t| (t.id.to_owned(), t.name().to_owned(), false))
                .collect();
            self.theme_cards(ui, &list, &mut pick);
        }
        head(ui, t!("Kendi temaların", "Your themes"));
        if !self.settings.my_themes.is_empty() {
            let list: Vec<(String, String, bool)> = self
                .settings
                .my_themes
                .iter()
                .map(|m| (m.key(), m.name.clone(), true))
                .collect();
            self.theme_cards(ui, &list, &mut pick);
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if widgets::pill(ui, t!("Yeni tema", "New theme"), false)
                .on_hover_text(t!(
                    "Şu anki renklerden başla",
                    "Start from the colours you see now"
                ))
                .clicked()
            {
                self.new_theme(None);
            }
            if widgets::pill(ui, t!("Kapaktan yap", "From the cover"), false)
                .on_hover_text(t!(
                    "Çalan parçanın kapağındaki renklerden tema üret",
                    "Build a theme from the playing track's cover"
                ))
                .clicked()
            {
                self.theme_from_cover();
            }
            if widgets::pill(ui, t!("Şaşırt beni", "Surprise me"), false)
                .on_hover_text(t!("Rastgele uyumlu renkler", "Random colours that go together"))
                .clicked()
            {
                self.random_theme();
            }
            let field = egui::TextEdit::singleline(&mut self.theme_code)
                .hint_text(t!("Tema kodu yapıştır", "Paste a theme code"))
                .margin(vec2(10.0, 7.0))
                .desired_width(190.0);
            if ui.add(field).changed() {
                let code = self.theme_code.clone();
                if self.add_theme_code(&code) {
                    self.theme_code.clear();
                }
            }
        });
        match pick {
            Some(Pick::Use(look)) => self.use_theme(&look),
            Some(Pick::Edit(id)) => self.edit_theme(id),
            Some(Pick::Copy(id)) => {
                if let Some(m) = self.settings.my_themes.iter().find(|m| m.id == id) {
                    ui.output_mut(|o| o.copied_text = m.code());
                    self.notify(
                        t!(
                            "Tema kodu kopyalandı, arkadaşın yapıştırınca aynısını görür",
                            "Theme code copied; your friend sees the same look after pasting it"
                        ),
                        false,
                    );
                }
            }
            Some(Pick::Delete(id)) => self.delete_theme(id),
            None => {}
        }
    }

    fn theme_cards(&self, ui: &mut egui::Ui, list: &[(String, String, bool)], pick: &mut Option<Pick>) {
        let p = theme::p();
        let dark = self.wants_dark();
        let cols = ((ui.available_width() + GAP) / (CARD_W + GAP)).floor().max(1.0);
        let w = (ui.available_width() - GAP * (cols - 1.0)) / cols;
        let rows = (list.len() as f32 / cols).ceil();
        let (area, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), rows * (CARD_H + GAP)), Sense::hover());
        for (i, (look, name, mine)) in list.iter().enumerate() {
            let at = vec2(
                (i as f32 % cols) * (w + GAP),
                (i as f32 / cols).floor() * (CARD_H + GAP),
            );
            let card = Rect::from_min_size(area.min + at, vec2(w, CARD_H));
            if !ui.is_rect_visible(card) {
                continue;
            }
            let resp = ui
                .interact(card, ui.id().with(("theme", look)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let sel = self.settings.look == *look;
            let pal = theme::build(
                &themes::choose(look, &self.settings.my_themes, dark),
                None,
                Behind::Glow,
            );
            let mini = Rect::from_min_size(card.min, vec2(w, PREVIEW_H));
            let rad = if pal.classic { 3.0 } else { 10.0 };
            let pt = ui.painter();
            if resp.hovered() || sel {
                widgets::shadow(pt, mini, rad, 14.0, 70);
            }
            preview(pt, mini, &pal, rad);
            if let Some(s) = Scene::of_look(look) {
                scene::preview(s, pt, mini.shrink(2.0), dark);
            }
            let ring = if sel {
                Stroke::new(2.0_f32, p.accent)
            } else if resp.hovered() {
                Stroke::new(1.5_f32, p.secondary)
            } else {
                Stroke::new(1.0_f32, p.outline)
            };
            pt.rect_stroke(
                mini.expand(if sel { 2.5 } else { 0.0 }),
                rad + if sel { 2.5 } else { 0.0 },
                ring,
            );
            if sel {
                let c = mini.right_top() + vec2(-3.0, 3.0);
                pt.circle_filled(c, 9.5, p.accent);
                icons::paint(
                    pt,
                    Icon::Check,
                    Rect::from_center_size(c, vec2(10.0, 10.0)),
                    p.on_accent,
                );
            }
            let color = if sel || resp.hovered() {
                p.text
            } else {
                p.secondary
            };
            let font = if sel {
                theme::bold(12.5)
            } else {
                theme::regular(12.5)
            };
            let g = widgets::one_line(ui, name, font, color, w - if *mine { 44.0 } else { 4.0 });
            let x = if *mine {
                card.left() + 2.0
            } else {
                card.center().x - g.size().x / 2.0
            };
            ui.painter().galley(pos2(x, mini.bottom() + 8.0), g, color);
            if *mine {
                let id = look.rsplit(':').next().and_then(|n| n.parse().ok()).unwrap_or(0);
                self.my_theme_tools(ui, card, id, pick);
                resp.context_menu(|ui| {
                    for (text, what) in [
                        (t!("Düzenle", "Edit"), Pick::Edit(id)),
                        (t!("Paylaşım kodunu kopyala", "Copy share code"), Pick::Copy(id)),
                        (t!("Sil", "Delete"), Pick::Delete(id)),
                    ] {
                        if ui.button(text).clicked() {
                            *pick = Some(what);
                            ui.close_menu();
                        }
                    }
                });
            }
            if resp.clicked() && pick.is_none() {
                *pick = Some(Pick::Use(look.clone()));
            }
        }
    }

    /// Kendi temanın adının yanındaki küçük düğmeler
    fn my_theme_tools(&self, ui: &mut egui::Ui, card: Rect, id: u64, pick: &mut Option<Pick>) {
        let p = theme::p();
        for (k, (icon, tip, what)) in [
            (
                Icon::Share,
                t!("Paylaşım kodunu kopyala", "Copy share code"),
                Pick::Copy(id),
            ),
            (Icon::Pencil, t!("Düzenle", "Edit"), Pick::Edit(id)),
        ]
        .into_iter()
        .enumerate()
        {
            let c = pos2(card.right() - 9.0 - k as f32 * 20.0, card.bottom() - 13.0);
            let r = ui
                .interact(
                    Rect::from_center_size(c, vec2(20.0, 20.0)),
                    ui.id().with(("theme_tool", id, k)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tip);
            let color = if r.hovered() { p.text } else { p.faint };
            icons::paint(
                ui.painter(),
                icon,
                Rect::from_center_size(c, vec2(13.0, 13.0)),
                color,
            );
            if r.clicked() {
                *pick = Some(what);
            }
        }
    }

    /// Temayı seç; vurgu da temanın kendi rengine döner
    pub(super) fn use_theme(&mut self, look: &str) {
        self.settings.look = look.to_owned();
        self.settings.accent = 0;
        self.apply_theme();
        self.save_settings();
    }

    fn add_theme(&mut self, mut m: MyTheme) -> u64 {
        let mine = &mut self.settings.my_themes;
        m.id = mine.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        if m.name.is_empty() {
            m.name = tf!("Temam {}", "My theme {}", m.id);
        }
        let id = m.id;
        mine.push(m);
        id
    }

    /// Yeni tema aç: verilen renklerden ya da ekrandaki temadan
    fn new_theme(&mut self, colors: Option<[u32; 6]>) {
        let (look, accent) = (self.settings.look.clone(), self.settings.accent);
        let colors = colors.unwrap_or_else(|| {
            let c = themes::choose(&look, &self.settings.my_themes, self.wants_dark());
            let t = c.tones;
            [t[0], t[3], t[5], t[8], t[9], t[10]]
        });
        let id = self.add_theme(MyTheme {
            colors,
            ..MyTheme::default()
        });
        self.use_theme(&format!("my:{id}"));
        self.theme_editor = Some(ThemeEditor {
            id,
            before: None,
            look,
            accent,
        });
    }

    fn edit_theme(&mut self, id: u64) {
        let Some(m) = self.settings.my_themes.iter().find(|m| m.id == id).cloned() else {
            return;
        };
        let (look, accent) = (self.settings.look.clone(), self.settings.accent);
        self.use_theme(&m.key());
        self.theme_editor = Some(ThemeEditor {
            id,
            before: Some(m),
            look,
            accent,
        });
    }

    fn delete_theme(&mut self, id: u64) {
        let Some(k) = self.settings.my_themes.iter().position(|m| m.id == id) else {
            return;
        };
        let m = self.settings.my_themes.remove(k);
        if self.theme_editor.as_ref().is_some_and(|e| e.id == id) {
            self.theme_editor = None;
        }
        if self.settings.look == m.key() {
            self.use_theme(themes::DEFAULT);
        }
        self.save_settings();
        self.notify_with(
            tf!("“{}” silindi", "“{}” deleted", m.name),
            vec![(t!("Geri al", "Undo"), super::NoticeAct::RestoreTheme(Box::new(m)))],
        );
    }

    /// Silinen temayı geri koy
    pub(super) fn restore_theme(&mut self, m: MyTheme) {
        let look = m.key();
        self.settings.my_themes.push(m);
        self.use_theme(&look);
    }

    /// Yapıştırılan paylaşım kodunu ekle; kod değilse `false`
    pub(super) fn add_theme_code(&mut self, text: &str) -> bool {
        let Some(m) = MyTheme::parse(text) else {
            return false;
        };
        // aynı tema ikinci kez yapıştırıldıysa yalnızca seç
        let same = self
            .settings
            .my_themes
            .iter()
            .find(|x| x.colors == m.colors)
            .map(MyTheme::key);
        let look = same.unwrap_or_else(|| format!("my:{}", self.add_theme(m)));
        self.use_theme(&look);
        self.notify(t!("Tema eklendi", "Theme added"), false);
        true
    }

    fn theme_from_cover(&mut self) {
        let Some(c) = self.backdrop.accent() else {
            self.notify(
                t!(
                    "Önce renkli kapaklı bir parça çal (siyah beyaz kapaktan renk çıkmıyor)",
                    "Play a track with a colourful cover first (black and white covers have no colour)"
                ),
                true,
            );
            return;
        };
        let colors = MyTheme::from_hue(themes::hue(c), 0.14, self.wants_dark());
        self.new_theme(Some(colors));
    }

    fn random_theme(&mut self) {
        let r = crate::util::next_rand(&mut self.rng);
        let hue = (r % 360) as f32 / 360.0;
        let spread = 0.08 + (r / 360 % 100) as f32 / 100.0 * 0.30;
        let colors = MyTheme::from_hue(hue, spread, self.wants_dark());
        // düzenleyici açıkken aynı temanın renklerini değiştir
        match &self.theme_editor {
            Some(e) => {
                let id = e.id;
                if let Some(m) = self.settings.my_themes.iter_mut().find(|m| m.id == id) {
                    m.colors = colors;
                }
                self.apply_theme();
            }
            None => self.new_theme(Some(colors)),
        }
    }

    pub(super) fn theme_editor_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.theme_editor.as_ref().map(|e| e.id) else {
            return;
        };
        let p = theme::p();
        let mut act = Edit::Keep;
        let (mut changed, mut random, mut copy) = (false, false, false);
        let Some(m) = self.settings.my_themes.iter_mut().find(|m| m.id == id) else {
            self.theme_editor = None;
            return;
        };
        egui::Window::new(t!("Kendi teman", "Your theme"))
            .id(egui::Id::new("theme_editor"))
            .collapsible(false)
            .resizable(false)
            .default_pos(pos2(ctx.screen_rect().right() - 380.0, 120.0))
            .fixed_size(vec2(320.0, 0.0))
            .show(ctx, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut m.name)
                        .char_limit(themes::NAME_MAX)
                        .margin(vec2(10.0, 7.0))
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(6.0);
                for (name, c) in MyTheme::fields().into_iter().zip(m.colors.iter_mut()) {
                    widgets::hrow(ui, 30.0, |ui| {
                        ui.label(RichText::new(name).size(14.0).color(p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut v = theme::from_u32(*c);
                            ui.spacing_mut().interact_size = vec2(44.0, 24.0);
                            if ui.color_edit_button_srgba(&mut v).changed() {
                                *c = theme::rgb_u32(v);
                                changed = true;
                            }
                            ui.label(RichText::new(format!("#{c:06X}")).size(12.0).color(p.secondary));
                        });
                    });
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t!(
                        "Yazı okunmayacak kadar zemine yakınsa kendiliğinden açılır ya da koyulaşır.",
                        "If the text is too close to the page colour, it's lightened or darkened for you."
                    ))
                    .size(12.0)
                    .color(p.secondary),
                );
                ui.add_space(8.0);
                widgets::hrow(ui, 34.0, |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    random = widgets::pill(ui, t!("Şaşırt beni", "Surprise me"), false).clicked();
                    copy = widgets::pill(ui, t!("Kodu kopyala", "Copy code"), false).clicked();
                });
                ui.add_space(6.0);
                ui.separator();
                widgets::hrow(ui, 36.0, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::accent_button(ui, t!("Kaydet", "Save")).clicked() {
                            act = Edit::Done;
                        }
                        if widgets::pill(ui, t!("Vazgeç", "Cancel"), false).clicked() {
                            act = Edit::Cancel;
                        }
                    });
                });
            });
        if copy {
            let code = m.code();
            ctx.output_mut(|o| o.copied_text = code);
            self.notify(t!("Tema kodu kopyalandı", "Theme code copied"), false);
        }
        if random {
            self.random_theme();
        }
        if changed {
            self.apply_theme();
        }
        match act {
            Edit::Keep => {}
            Edit::Done => {
                if let Some(m) = self.settings.my_themes.iter_mut().find(|m| m.id == id) {
                    m.name = themes::clean_name(&m.name);
                    if m.name.is_empty() {
                        m.name = tf!("Temam {}", "My theme {}", id);
                    }
                }
                self.theme_editor = None;
                self.save_settings();
            }
            Edit::Cancel => self.cancel_theme_edit(),
        }
    }

    /// Düzenlemeden vazgeç: yeni tema silinir, eskisi önceki haline döner
    pub(super) fn cancel_theme_edit(&mut self) {
        let Some(e) = self.theme_editor.take() else { return };
        let mine = &mut self.settings.my_themes;
        match e.before {
            Some(old) => {
                if let Some(m) = mine.iter_mut().find(|m| m.id == e.id) {
                    *m = old;
                }
            }
            None => mine.retain(|m| m.id != e.id),
        }
        self.settings.look = e.look;
        self.settings.accent = e.accent;
        self.apply_theme();
        self.save_settings();
    }

    /// Temanın adı (komut paletinde)
    pub(super) fn theme_names(&self) -> Vec<(String, String)> {
        let ready = THEMES.iter().map(|t| (t.id.to_owned(), t.name().to_owned()));
        let mine = self.settings.my_themes.iter().map(|m| (m.key(), m.name.clone()));
        ready.chain(mine).collect()
    }
}
