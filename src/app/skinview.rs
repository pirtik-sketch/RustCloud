//! Rust, app/skinview.rs, deri giymiş mini oynatıcı — klasik .wsz derisinin ana penceresi, altında isteğe bağlı
//! ekolayzer ve sıra. Pikseller tam kat büyütülür, yumuşatılmaz. Pencerenin Windows başlığı yerinde kalır; derinin
//! başlığından tutup taşınabilir. Ayarlardaki deri kartları da burada.

use super::widgets::{self, one_line};
use super::{App, Msg, Repeat};
use crate::eq::{MAX_DB, PRESETS};
use crate::skin::{self, cut, glyph, Cut, Part, Skin, HIGH, WIDE};
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, Frame, Mesh, Pos2, Rect, RichText, Sense, TextureHandle,
    Vec2, ViewportCommand, WindowLevel,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Ayarda kendi derimizin adı
pub(super) const OWN: &str = "own";
/// Derilerin bulunduğu site
const MUSEUM: &str = "https://skins.webamp.org";
/// Spektrum çubuğu
const BARS: usize = 19;
/// Sıranın satır boyu ve büyüme adımı, deri pikseli
const ROW: usize = 13;
const STEP: usize = 29;
/// Kayan yazıda bir iletinin kaldığı süre
const SAY: Duration = Duration::from_millis(1600);

#[derive(Default)]
pub(super) struct Deck {
    /// yüklenen deri hangi ayardan geldi
    key: String,
    skin: Option<Rc<Skin>>,
    tex: HashMap<Part, TextureHandle>,
    /// sıradaki ilk görünen satır ve seçili parça
    top: f32,
    sel: Option<usize>,
    /// çalan parça değişince ona kaydırılır
    follow: Option<usize>,
    say: Option<(String, Instant)>,
    /// kayan yazı: hangi ad, ne zamandır
    name: (String, Option<Instant>),
    peaks: [f32; BARS],
    /// kalan süre yazsın
    left: bool,
    /// sürüklenen konum (0..1)
    seek: Option<f32>,
    /// sıranın boyu tutulduğunda kaç adımdı
    grip: Option<(f32, u8)>,
    /// ayarlardaki kartlar: dosya, ad, resim
    pics: Option<Vec<(String, String, TextureHandle)>>,
    asked: bool,
}

fn dir() -> Option<PathBuf> {
    crate::session::config_dir().map(|d| d.join("skins"))
}

pub(super) fn is_skin(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wsz"))
}

/// Klasördeki deriler, ada göre
fn installed() -> Vec<PathBuf> {
    let Some(rd) = dir().and_then(|d| std::fs::read_dir(d).ok()) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_skin(p) || p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")))
        .collect();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    v
}

fn stem(p: &std::path::Path) -> String {
    let s = p.file_stem().map(|s| s.to_string_lossy().replace('_', " "));
    s.unwrap_or_default().trim().to_owned()
}

fn image(s: &skin::Sheet) -> ColorImage {
    ColorImage {
        size: [s.w, s.h],
        pixels: s.px.clone(),
    }
}

/// Çizim tahtası: bir bölümün sol üst köşesi ve deri pikselinin boyu
struct Board<'a> {
    ui: &'a egui::Ui,
    q: egui::Painter,
    at: Pos2,
    k: f32,
    skin: Rc<Skin>,
    tex: &'a HashMap<Part, TextureHandle>,
}

impl Board<'_> {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at + vec2(x, y) * self.k, vec2(w, h) * self.k)
    }

    fn put(&self, c: Cut, x: f32, y: f32) {
        let (Some(c), Some(t)) = (self.skin.fit(c), self.tex.get(&c.part)) else {
            return;
        };
        let s = t.size_vec2();
        let uv = Rect::from_min_size(
            pos2(c.x as f32 / s.x, c.y as f32 / s.y),
            vec2(c.w as f32 / s.x, c.h as f32 / s.y),
        );
        let r = self.rect(x, y, c.w as f32, c.h as f32);
        self.q.image(t.id(), r, uv, Color32::WHITE);
    }

    fn sense(&self, id: &str, x: f32, y: f32, w: f32, h: f32, s: Sense) -> egui::Response {
        self.ui
            .interact(self.rect(x, y, w, h), self.ui.id().with(("skin", id)), s)
    }

    /// Basılınca `dx, dy` kadar ötedeki resmi gösteren düğme; `on`: açık hâlinin resmi
    fn button(&self, id: &str, c: Cut, x: f32, y: f32, held: (usize, usize), tip: &str) -> bool {
        let r = self.sense(id, x, y, c.w as f32, c.h as f32, Sense::click());
        let down = r.is_pointer_button_down_on();
        let c = if down {
            Cut {
                x: c.x + held.0,
                y: c.y + held.1,
                ..c
            }
        } else {
            c
        };
        self.put(c, x, y);
        r.on_hover_text(tip).clicked()
    }

    /// Başlıktaki küçük düğme: resmi zeminde, yalnızca basılıyken çizilir
    fn corner(&self, id: &str, held: Cut, x: f32, y: f32, tip: &str) -> bool {
        let r = self.sense(id, x, y, 9.0, 9.0, Sense::click());
        if r.is_pointer_button_down_on() {
            self.put(held, x, y);
        }
        r.on_hover_text(tip).clicked()
    }

    /// Yazıyı derinin harfleriyle yaz; karşılığı olmayan harf varsa düz yazı tipiyle
    fn write(&self, text: &str, x: f32, y: f32, clip: Rect, font: f32) {
        if text.chars().all(|c| glyph(c).is_some()) {
            for (i, c) in text.chars().enumerate() {
                let cx = x + i as f32 * 5.0;
                let r = self.rect(cx, y, 5.0, 6.0);
                if r.right() > clip.left() && r.left() < clip.right() {
                    let b = Board {
                        q: self.q.with_clip_rect(clip),
                        tex: self.tex,
                        skin: self.skin.clone(),
                        ..*self
                    };
                    b.put(glyph(c).unwrap_or(skin::BLANK), cx, y);
                }
            }
        } else {
            let c = self.skin.ink();
            let at = self.at + vec2(x, y + 3.0) * self.k;
            let clip = clip.expand2(vec2(0.0, 2.0 * self.k));
            self.q
                .with_clip_rect(clip)
                .text(at, Align2::LEFT_CENTER, text, theme::regular(font * self.k), c);
        }
    }
}

/// Yazının eni, deri pikseli
fn width(b: &Board, text: &str, font: f32) -> f32 {
    if text.chars().all(|c| glyph(c).is_some()) {
        return text.chars().count() as f32 * 5.0;
    }
    let g =
        b.q.layout_no_wrap(text.to_owned(), theme::regular(font * b.k), Color32::WHITE);
    g.size().x / b.k
}

impl App {
    pub(super) fn skin_on(&self) -> bool {
        !self.settings.skin.is_empty()
    }

    /// Bir deri pikseli kaç nokta: ekranda hep tam sayıda piksel
    fn skin_scale(&self) -> f32 {
        let native = self.ctx.native_pixels_per_point().unwrap_or(1.0);
        let px = (self.settings.skin_size as f32 * native).round().max(1.0);
        px / self.ctx.pixels_per_point().max(0.1)
    }

    fn list_high(&self) -> usize {
        HIGH + STEP * self.settings.skin_rows as usize
    }

    /// Mini pencerenin boyu: (en az, şimdi, sabit mi)
    fn mini_size(&self) -> (Vec2, Vec2, bool) {
        if !self.skin_on() {
            return (vec2(320.0, 110.0), vec2(420.0, 110.0), false);
        }
        let s = &self.settings;
        let high = HIGH + if s.skin_eq { HIGH } else { 0 } + if s.skin_list { self.list_high() } else { 0 };
        let size = vec2(WIDE as f32, high as f32) * self.skin_scale();
        (size, size, true)
    }

    /// Mini pencereyi görünümüne göre boyutlandır
    pub(super) fn fit_mini(&self) {
        let (min, size, fixed) = self.mini_size();
        let max = if fixed { size } else { Vec2::INFINITY };
        for c in [
            ViewportCommand::MaxInnerSize(Vec2::INFINITY), // büyürken eski sınıra takılmasın
            ViewportCommand::MinInnerSize(min),
            ViewportCommand::InnerSize(size),
            ViewportCommand::MaxInnerSize(max),
        ] {
            self.ctx.send_viewport_cmd(c);
        }
    }

    /// Ayardaki deriyi yükle (değiştiyse)
    fn load_skin(&mut self) {
        if self.deck.key == self.settings.skin && self.deck.skin.is_some() {
            return;
        }
        let key = self.settings.skin.clone();
        let read = |file: &str| -> Result<Skin, String> {
            let path = dir().ok_or("?")?.join(file);
            let b = std::fs::read(&path).map_err(|e| e.to_string())?;
            Skin::read(&stem(&path), &b)
        };
        let skin = match key.as_str() {
            OWN => Skin::own(),
            file => read(file).unwrap_or_else(|e| {
                self.notify(tf!("Deri açılamadı: {}", "Couldn't open the skin: {}", e), true);
                self.settings.skin = OWN.into();
                Skin::own()
            }),
        };
        self.deck.tex = Part::ALL
            .into_iter()
            .filter_map(|p| {
                let name = format!("skin_{p:?}");
                let img = image(skin.sheet(p)?);
                Some((p, self.ctx.load_texture(name, img, egui::TextureOptions::NEAREST)))
            })
            .collect();
        self.deck.key = self.settings.skin.clone();
        self.deck.skin = Some(Rc::new(skin));
    }

    pub(super) fn wear_skin(&mut self, key: &str) {
        self.settings.skin = key.to_owned();
        self.save_settings();
        if self.mini && self.pill.is_none() && self.finder.is_none() {
            self.fit_mini();
        }
    }

    /// Bırakılan ya da açılan .wsz: klasöre kopyala ve giy
    pub(super) fn install_skin(&mut self, path: &std::path::Path) {
        let name = stem(path);
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let (Some(file), Some(dir)) = (file, dir()) else {
            return;
        };
        let done = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| Skin::read(&name, &b).map(|_| b))
            .and_then(|b| {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                std::fs::write(dir.join(&file), b).map_err(|e| e.to_string())
            });
        match done {
            Ok(()) => {
                self.deck.key.clear(); // aynı adla yenisi gelmiş olabilir
                self.deck.pics = None;
                self.deck.asked = false;
                self.wear_skin(&file);
                let text = tf!(
                    "“{}” derisi giyildi. Mini oynatıcı: Ctrl+M",
                    "Wearing “{}”. Mini player: Ctrl+M",
                    name
                );
                self.notify(text, false);
            }
            Err(e) => self.notify(tf!("Deri açılamadı: {}", "Couldn't open the skin: {}", e), true),
        }
    }

    fn deck_say(&mut self, text: String) {
        self.deck.say = Some((text, Instant::now()));
    }

    // ---------------------------------------------------------------- pencere

    pub(super) fn skin_view(&mut self, ctx: &egui::Context) {
        self.load_skin();
        let Some(skin) = self.deck.skin.clone() else {
            return;
        };
        let k = self.skin_scale();
        let tex = self.deck.tex.clone();
        egui::CentralPanel::default()
            .frame(Frame::none().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                ui.style_mut().interaction.tooltip_delay = 0.7;
                let hold = ui.interact(full, ui.id().with("skin_hold"), Sense::click_and_drag());
                let mut b = Board {
                    q: ui.painter().clone(),
                    ui,
                    at: full.min,
                    k,
                    skin,
                    tex: &tex,
                };
                self.deck_main(&b, &hold);
                let mut y = HIGH;
                if self.settings.skin_eq {
                    b.at = full.min + vec2(0.0, y as f32 * k);
                    self.deck_eq(&b);
                    y += HIGH;
                }
                if self.settings.skin_list {
                    b.at = full.min + vec2(0.0, y as f32 * k);
                    self.deck_list(&b);
                }
                hold.context_menu(|ui| self.deck_menu(ui));
            });
        if self.is_playing() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    /// Sağ tık menüsü
    fn deck_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(220.0);
        let mut fit = false;
        ui.label(
            RichText::new(t!("Boy", "Size"))
                .size(12.0)
                .color(theme::p().secondary),
        );
        ui.horizontal(|ui| {
            for n in 1..=4u8 {
                if widgets::chip(ui, &format!("{n}×"), self.settings.skin_size == n).clicked() {
                    self.settings.skin_size = n;
                    fit = true;
                }
            }
        });
        ui.separator();
        let s = &mut self.settings;
        for (on, name) in [
            (&mut s.skin_eq, t!("Ekolayzer", "Equalizer")),
            (&mut s.skin_list, t!("Sıra", "Queue")),
        ] {
            fit |= ui.checkbox(on, name).changed();
        }
        if ui
            .checkbox(&mut s.mini_on_top, t!("Hep üstte", "Always on top"))
            .changed()
        {
            self.deck_level();
            self.save_settings();
        }
        ui.separator();
        ui.menu_button(t!("Deri", "Skin"), |ui| {
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                let list = installed();
                let own = (OWN.to_owned(), "RustCloud".to_owned());
                let files = list.iter().filter_map(|p| {
                    let f = p.file_name()?.to_string_lossy().into_owned();
                    Some((f, stem(p)))
                });
                for (key, name) in std::iter::once(own).chain(files) {
                    if ui.selectable_label(self.settings.skin == key, name).clicked() {
                        self.wear_skin(&key);
                        ui.close_menu();
                    }
                }
            });
        });
        if ui
            .button(t!("Derisiz mini oynatıcı", "Mini player without a skin"))
            .clicked()
        {
            self.wear_skin("");
            ui.close_menu();
        }
        if ui.button(t!("Köşe hapı", "Corner pill")).clicked() {
            self.set_pill(true);
            ui.close_menu();
        }
        if ui
            .button(t!("Tam pencere (Ctrl+M)", "Full window (Ctrl+M)"))
            .clicked()
        {
            self.set_mini(false);
            ui.close_menu();
        }
        if fit {
            self.save_settings();
            self.fit_mini();
        }
    }

    fn deck_level(&self) {
        let level = match self.settings.mini_on_top {
            true => WindowLevel::AlwaysOnTop,
            false => WindowLevel::Normal,
        };
        self.ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
    }

    fn deck_main(&mut self, b: &Board, hold: &egui::Response) {
        b.put(skin::BACK, 0.0, 0.0);
        let front = self.was_focused;
        b.put(if front { skin::TITLE } else { skin::TITLE_IDLE }, 0.0, 0.0);
        // başlıktan (ve boş yerlerinden) tutup taşı
        let main = b.rect(0.0, 0.0, WIDE as f32, HIGH as f32);
        let press = b.ui.input(|i| i.pointer.press_origin());
        if hold.drag_started_by(egui::PointerButton::Primary) && press.is_some_and(|p| main.contains(p)) {
            self.ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let menu = b.sense("menu", 6.0, 3.0, 9.0, 9.0, Sense::click());
        if menu.is_pointer_button_down_on() {
            b.put(cut(Part::Title, 0, 9, 9, 9), 6.0, 3.0);
        }
        let menu_id = b.ui.id().with("skin_menu");
        if menu.clicked() {
            b.ui.memory_mut(|m| m.toggle_popup(menu_id));
        }
        egui::popup_below_widget(
            b.ui,
            menu_id,
            &menu,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| self.deck_menu(ui),
        );
        let held = cut(Part::Title, 9, 9, 9, 9);
        if b.corner("min", held, 244.0, 3.0, t!("Küçült", "Minimise")) {
            self.ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        let held = cut(Part::Title, 9, 18, 9, 9);
        if b.corner("shade", held, 254.0, 3.0, t!("Köşe hapı", "Corner pill")) {
            return self.set_pill(true);
        }
        let held = cut(Part::Title, 18, 9, 9, 9);
        if b.corner(
            "close",
            held,
            264.0,
            3.0,
            t!("Tam pencereye dön", "Back to the full window"),
        ) {
            return self.set_mini(false);
        }
        self.deck_letters(b);
        self.deck_screen(b);

        // ses ve denge
        let v = if self.muted { 0.0 } else { self.volume };
        let r = b.sense("volume", 107.0, 57.0, 68.0, 13.0, Sense::click_and_drag());
        b.put(
            cut(Part::Volume, 0, 15 * (v * 27.0).round() as usize, 68, 13),
            107.0,
            57.0,
        );
        let knob = if r.dragged() {
            skin::VOLUME_KNOB_HELD
        } else {
            skin::VOLUME_KNOB
        };
        b.put(knob, 107.0 + (v * 54.0).round(), 58.0);
        if let Some(p) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on()) {
            let v = ((p.x - b.at.x) / b.k - 107.0 - 7.0) / 54.0;
            self.set_volume(v);
            self.deck_say(tf!("SES: %{:.0}", "VOLUME: {:.0}%", self.volume * 100.0));
        }
        if r.drag_stopped() || r.clicked() {
            self.save_settings();
        }
        let wheel = b.ui.input(|i| i.smooth_scroll_delta.y);
        let over = b.rect(0.0, 0.0, WIDE as f32, HIGH as f32);
        if wheel != 0.0 && b.ui.rect_contains_pointer(over) {
            self.set_volume(self.volume + wheel / 900.0);
            self.deck_say(tf!("SES: %{:.0}", "VOLUME: {:.0}%", self.volume * 100.0));
            self.save_settings();
        }
        let d = self.settings.balance;
        let r = b.sense("balance", 177.0, 57.0, 38.0, 13.0, Sense::click_and_drag());
        b.put(
            cut(Part::Balance, 9, 15 * (d.abs() * 27.0).round() as usize, 38, 13),
            177.0,
            57.0,
        );
        let knob = if r.dragged() {
            skin::BALANCE_KNOB_HELD
        } else {
            skin::BALANCE_KNOB
        };
        b.put(knob, 177.0 + ((d + 1.0) * 12.0).round(), 58.0);
        if let Some(p) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on()) {
            let d = ((p.x - b.at.x) / b.k - 177.0 - 7.0) / 12.0 - 1.0;
            // ortaya yakınken ortaya otur
            let d = if d.abs() < 0.18 { 0.0 } else { d.clamp(-1.0, 1.0) };
            self.settings.balance = d;
            self.apply_fx();
            self.deck_say(match (d * 100.0).round() as i32 {
                0 => t!("DENGE: ORTA", "BALANCE: CENTER").to_owned(),
                n if n < 0 => tf!("DENGE: %{} SOL", "BALANCE: {}% LEFT", -n),
                n => tf!("DENGE: %{} SAĞ", "BALANCE: {}% RIGHT", n),
            });
        }
        if r.drag_stopped() || r.clicked() {
            self.save_settings();
        }

        // ekolayzer ve sıra
        let mut fit = false;
        let (eq, list) = (self.settings.skin_eq, self.settings.skin_list);
        let lit = |c: Cut, on: bool, d: usize| Cut {
            y: c.y + if on { d } else { 0 },
            ..c
        };
        if b.button(
            "eq",
            lit(skin::EQ_BTN, eq, 12),
            219.0,
            58.0,
            (46, 0),
            t!("Ekolayzer", "Equalizer"),
        ) {
            self.settings.skin_eq = !eq;
            fit = true;
        }
        if b.button(
            "list",
            lit(skin::LIST_BTN, list, 12),
            242.0,
            58.0,
            (46, 0),
            t!("Sıra", "Queue"),
        ) {
            self.settings.skin_list = !list;
            fit = true;
        }
        if fit {
            self.save_settings();
            self.fit_mini();
        }

        self.deck_seek(b);
        // çalma düğmeleri
        let playing = self.is_playing();
        if b.button("prev", skin::PREV, 16.0, 88.0, (0, 18), t!("Önceki", "Previous")) {
            self.prev();
        }
        if b.button("play", skin::PLAY, 39.0, 88.0, (0, 18), t!("Çal", "Play")) {
            // çalarken basılınca baştan
            if playing {
                self.seek_ms(0);
            } else {
                self.toggle();
            }
        }
        if b.button("pause", skin::PAUSE, 62.0, 88.0, (0, 18), t!("Duraklat", "Pause")) {
            self.toggle();
        }
        if b.button("stop", skin::STOP, 85.0, 88.0, (0, 18), t!("Durdur", "Stop")) {
            if playing {
                self.toggle();
            }
            self.seek_ms(0);
        }
        if b.button("next", skin::NEXT, 108.0, 88.0, (0, 18), t!("Sonraki", "Next")) {
            self.next(false);
        }
        if b.button(
            "eject",
            skin::EJECT,
            136.0,
            89.0,
            (0, 16),
            t!("Tam pencereye dön", "Back to the full window"),
        ) {
            return self.set_mini(false);
        }
        if b.button(
            "shuffle",
            lit(skin::SHUFFLE, self.shuffle, 30),
            164.0,
            89.0,
            (0, 15),
            t!("Karıştır", "Shuffle"),
        ) {
            let on = !self.shuffle;
            self.set_shuffle(on);
        }
        let on = self.repeat != Repeat::Off;
        let tip = match self.repeat {
            Repeat::Off => t!("Tekrar: kapalı", "Repeat: off"),
            Repeat::All => t!("Tekrar: hepsi", "Repeat: all"),
            Repeat::One => t!("Tekrar: bu parça", "Repeat: this track"),
        };
        if b.button("repeat", lit(skin::REPEAT, on, 30), 210.0, 89.0, (0, 15), tip) {
            self.repeat = self.repeat.cycle();
            self.save_settings();
            self.deck_say(
                match self.repeat {
                    Repeat::Off => t!("TEKRAR: KAPALI", "REPEAT: OFF"),
                    Repeat::All => t!("TEKRAR: HEPSİ", "REPEAT: ALL"),
                    Repeat::One => t!("TEKRAR: BU PARÇA", "REPEAT: THIS TRACK"),
                }
                .to_owned(),
            );
        }
        let about = b.sense("about", 253.0, 91.0, 13.0, 15.0, Sense::click());
        if about.on_hover_text("RustCloud").clicked() {
            self.set_mini(false);
        }
    }

    /// Soldaki O A I D V harfleri
    fn deck_letters(&mut self, b: &Board) {
        b.put(cut(Part::Title, 304, 0, 8, 43), 10.0, 22.0);
        let list = [
            (
                "o",
                25.0,
                cut(Part::Title, 304, 47, 8, 8),
                t!("Boy: bir büyüğü", "Size: one step up"),
            ),
            (
                "a",
                33.0,
                cut(Part::Title, 312, 55, 8, 7),
                t!("Hep üstte", "Always on top"),
            ),
            (
                "i",
                40.0,
                cut(Part::Title, 320, 62, 8, 7),
                t!("Parça sayfası", "Track page"),
            ),
            (
                "d",
                47.0,
                cut(Part::Title, 328, 69, 8, 8),
                t!("İki kat büyüt", "Double size"),
            ),
            (
                "v",
                55.0,
                cut(Part::Title, 336, 77, 8, 7),
                t!("Spektrum, dalga, boş", "Bars, wave, blank"),
            ),
        ];
        for (id, y, lit, tip) in list {
            let r = b.sense(id, 10.0, y, 8.0, lit.h as f32, Sense::click());
            let on = match id {
                "a" => self.settings.mini_on_top,
                "d" => self.settings.skin_size == 2,
                _ => false,
            };
            if on || r.is_pointer_button_down_on() {
                b.put(lit, 10.0, y);
            }
            if !r.on_hover_text(tip).clicked() {
                continue;
            }
            match id {
                "o" => {
                    self.settings.skin_size = self.settings.skin_size % 4 + 1;
                    self.fit_mini();
                }
                "a" => {
                    self.settings.mini_on_top = !self.settings.mini_on_top;
                    self.deck_level();
                }
                "i" => {
                    if let Some(t) = self.current().cloned() {
                        self.set_mini(false);
                        self.open_track(t);
                    }
                }
                "d" => {
                    self.settings.skin_size = if self.settings.skin_size == 2 { 1 } else { 2 };
                    self.fit_mini();
                }
                _ => self.settings.skin_vis = (self.settings.skin_vis + 1) % 3,
            }
            self.save_settings();
        }
    }

    /// Saat, spektrum, kayan ad ve ses bilgisi
    fn deck_screen(&mut self, b: &Board) {
        let st = self.player.status();
        let (on, playing) = (st.active, self.is_playing());
        let icon = match (on, playing) {
            (false, _) => skin::STOPPED,
            (_, true) => skin::PLAYING,
            _ => skin::PAUSED,
        };
        b.put(icon, 26.0, 28.0);
        let dur = self.current().map_or(0, |t| t.duration_ms());
        let pos = self.pos_ms().min(dur.max(1));
        let time = b.ui.input(|i| i.time);
        let r = b.sense("time", 36.0, 24.0, 66.0, 16.0, Sense::click());
        if r.on_hover_text(t!("Geçen / kalan süre", "Elapsed / remaining"))
            .clicked()
        {
            self.deck.left = !self.deck.left;
        }
        if on && (playing || time.fract() < 0.6) {
            let ex = b.skin.sheet(Part::DigitsEx).is_some();
            let part = if ex { Part::DigitsEx } else { Part::Digits };
            let secs = match self.deck.left {
                true => dur.saturating_sub(pos) / 1000,
                false => pos / 1000,
            };
            if self.deck.left {
                match ex {
                    true => b.put(cut(part, 99, 0, 9, 13), 36.0, 26.0),
                    // eski derilerde eksi, ikinin orta çizgisinden
                    false => b.put(cut(part, 20, 6, 5, 1), 38.0, 32.0),
                }
            }
            // yüz dakikayı geçince saat ve dakika
            let (a, z) = if secs >= 6000 {
                (secs / 3600, secs / 60 % 60)
            } else {
                (secs / 60, secs % 60)
            };
            for (n, x) in [
                (a / 10 % 10, 48.0),
                (a % 10, 60.0),
                (z / 10, 78.0),
                (z % 10, 90.0),
            ] {
                b.put(cut(part, n as usize * 9, 0, 9, 13), x, 26.0);
            }
        }
        if !playing && on {
            b.ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        self.deck_vis(b, playing);

        // ad
        let area = b.rect(111.0, 26.0, 154.0, 8.0);
        let name = match self.current() {
            Some(t) => {
                let n = self.cur.map_or(1, |c| c + 1);
                format!(
                    "{n}. {} - {} ({})",
                    t.artist(),
                    t.title(),
                    fmt_time(t.duration_ms())
                )
            }
            None => "RUSTCLOUD".to_owned(),
        };
        if self.deck.name.0 != name {
            self.deck.name = (name.clone(), Some(Instant::now()));
        }
        let notice = self.notice.as_ref().map(|n| n.msg.clone());
        let said = self
            .deck
            .say
            .as_ref()
            .filter(|s| s.1.elapsed() < SAY)
            .map(|s| s.0.clone());
        match said.or(notice) {
            Some(text) => {
                b.write(&text, 111.0, 27.0, area, 7.4);
                b.ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
            None => {
                let w = width(b, &name, 7.4);
                if w <= 154.0 {
                    b.write(&name, 111.0, 27.0, area, 7.4);
                } else {
                    let gap = "  ***  ";
                    let loop_ = w + width(b, gap, 7.4);
                    let t = self.deck.name.1.map_or(0.0, |t| t.elapsed().as_secs_f32());
                    // önce biraz bekler, sonra piksel piksel kayar
                    let x = if playing {
                        ((t - 1.5).max(0.0) * 22.0).floor() % loop_
                    } else {
                        0.0
                    };
                    b.write(&format!("{name}{gap}"), 111.0 - x, 27.0, area, 7.4);
                    b.write(&name, 111.0 - x + loop_, 27.0, area, 7.4);
                }
            }
        }
        if let Some(t) = self.current().cloned() {
            let r = b.sense("name", 109.0, 24.0, 158.0, 12.0, Sense::click());
            if r.double_clicked() {
                self.set_mini(false);
                self.open_track(t);
            }
        }
        // bit hızı ve örnekleme
        if on {
            let kbps = self.stream_kbps().to_string();
            let khz = (self.tap.rate() / 1000).max(1).to_string();
            b.write(
                &format!("{kbps:>3}"),
                111.0,
                43.0,
                b.rect(111.0, 42.0, 15.0, 8.0),
                6.0,
            );
            b.write(
                &format!("{khz:>2}"),
                156.0,
                43.0,
                b.rect(156.0, 42.0, 10.0, 8.0),
                6.0,
            );
        }
        b.put(skin::MONO, 212.0, 41.0);
        b.put(if on { skin::STEREO_ON } else { skin::STEREO }, 239.0, 41.0);
    }

    /// Çalan akışın bit hızı, kbit/sn
    fn stream_kbps(&self) -> u32 {
        let preset = self
            .current()
            .and_then(|t| t.pick_transcoding())
            .and_then(|t| t.preset.clone())
            .unwrap_or_default();
        match preset.as_str() {
            p if p.contains("256") => 256,
            p if p.contains("160") => 160,
            p if p.contains("96") => 96,
            _ => 128,
        }
    }

    fn deck_vis(&mut self, b: &Board, playing: bool) {
        let r = b.sense("vis", 24.0, 43.0, 76.0, 16.0, Sense::click());
        if r.clicked() {
            self.settings.skin_vis = (self.settings.skin_vis + 1) % 3;
            self.save_settings();
        }
        let vis = b.skin.colors.vis;
        let mut m = Mesh::default();
        let mut dot = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
            m.add_colored_rect(b.rect(24.0 + x, 43.0 + y, w, h), c);
        };
        match self.settings.skin_vis {
            0 => {
                let n = self.viz_bands.len();
                for i in 0..BARS {
                    let (from, to) = (i * n / BARS, ((i + 1) * n / BARS).max(i * n / BARS + 1).min(n));
                    let v = self.viz_bands[from..to].iter().copied().fold(0.0f32, f32::max);
                    let v = if playing {
                        (v * 16.0).round().clamp(0.0, 16.0)
                    } else {
                        0.0
                    };
                    let p = &mut self.deck.peaks[i];
                    *p = if v >= *p { v } else { (*p - 0.22).max(0.0) };
                    let x = i as f32 * 4.0;
                    for row in 0..v as usize {
                        let y = 15 - row;
                        dot(x, y as f32, 3.0, 1.0, vis[2 + y]);
                    }
                    let top = p.round();
                    if top >= 1.0 {
                        dot(x, 16.0 - top, 3.0, 1.0, vis[23]);
                    }
                }
            }
            1 if playing && !self.viz_scope.is_empty() => {
                let n = self.viz_scope.len();
                let mut last = None;
                for i in 0..76 {
                    let v = self.viz_scope[i * n / 76];
                    let y = (7.5 - v * 9.0).round().clamp(0.0, 15.0);
                    let (a, z) = match last {
                        Some(l) if l < y => (l + 1.0, y),
                        Some(l) if l > y => (y, l - 1.0),
                        _ => (y, y),
                    };
                    let far = ((y - 7.5).abs() / 1.7) as usize;
                    dot(i as f32, a, 1.0, z - a + 1.0, vis[18 + far.min(4)]);
                    last = Some(y);
                }
            }
            _ => {}
        }
        b.q.add(egui::Shape::mesh(m));
    }

    fn deck_seek(&mut self, b: &Board) {
        let dur = self.current().map_or(0, |t| t.duration_ms());
        b.put(skin::SEEK, 16.0, 72.0);
        if dur == 0 {
            return;
        }
        let r = b.sense("seek", 16.0, 72.0, 248.0, 10.0, Sense::click_and_drag());
        if let Some(p) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on()) {
            let f = (((p.x - b.at.x) / b.k - 16.0 - 14.5) / 219.0).clamp(0.0, 1.0);
            self.deck.seek = Some(f);
            let to = fmt_time((f as f64 * dur as f64) as u64);
            self.deck_say(tf!("SAR: {}/{}", "SEEK TO: {}/{}", to, fmt_time(dur)));
        }
        if r.drag_stopped() || r.clicked() {
            if let Some(f) = self.deck.seek.take() {
                self.seek_frac(f);
            }
        }
        let held = self.deck.seek.is_some();
        let f = self
            .deck
            .seek
            .unwrap_or(self.pos_ms() as f32 / dur as f32)
            .clamp(0.0, 1.0);
        let knob = if held {
            skin::SEEK_KNOB_HELD
        } else {
            skin::SEEK_KNOB
        };
        b.put(knob, 16.0 + (f * 219.0).round(), 72.0);
    }

    // ---------------------------------------------------------------- ekolayzer

    fn deck_eq(&mut self, b: &Board) {
        b.put(cut(Part::Eq, 0, 0, 275, 116), 0.0, 0.0);
        let y = if self.was_focused { 134 } else { 149 };
        b.put(cut(Part::Eq, 0, y, 275, 14), 0.0, 0.0);
        let close = t!("Ekolayzeri kapat", "Close the equalizer");
        if b.corner("eq_close", cut(Part::Eq, 0, 125, 9, 9), 264.0, 3.0, close) {
            self.settings.skin_eq = false;
            self.save_settings();
            return self.fit_mini();
        }
        let on = self.settings.eq.enabled;
        // gölge düğmesi de paneli toplar
        if b.sense("eq_shade", 254.0, 3.0, 9.0, 9.0, Sense::click())
            .on_hover_text(close)
            .clicked()
        {
            self.settings.skin_eq = false;
            self.save_settings();
            return self.fit_mini();
        }
        let x = if on { 69 } else { 10 };
        let tip = t!("Aç / kapat", "On / off");
        if b.button("eq_on", cut(Part::Eq, x, 119, 26, 12), 14.0, 18.0, (118, 0), tip) {
            self.settings.eq.enabled = !on;
            self.eq_changed();
            self.save_settings();
        }
        let safe = self.settings.eq.safe;
        let x = if safe { 95 } else { 36 };
        let tip = t!("Patlamayı önle", "Prevent clipping");
        if b.button(
            "eq_auto",
            cut(Part::Eq, x, 119, 32, 12),
            40.0,
            18.0,
            (118, 0),
            tip,
        ) {
            self.settings.eq.safe = !safe;
            self.eq_changed();
            self.save_settings();
        }
        // hazır ayarlar
        let r = b.sense("eq_presets", 217.0, 18.0, 44.0, 12.0, Sense::click());
        let y = if r.is_pointer_button_down_on() { 176 } else { 164 };
        b.put(cut(Part::Eq, 224, y, 44, 12), 217.0, 18.0);
        let id = b.ui.id().with("skin_presets");
        if r.clicked() {
            b.ui.memory_mut(|m| m.toggle_popup(id));
        }
        let mut pick = None;
        egui::popup_below_widget(b.ui, id, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(150.0);
            for (tr, en, g) in &PRESETS {
                if ui
                    .selectable_label(false, if crate::i18n::en() { *en } else { *tr })
                    .clicked()
                {
                    pick = Some(*g);
                }
            }
            for p in &self.settings.eq_user {
                if ui.selectable_label(false, &p.name).clicked() {
                    pick = Some(p.gains_db);
                }
            }
        });
        if let Some(g) = pick {
            self.eq_apply(g, 0.0);
        }
        // eğri
        let gains = self.settings.eq.gains_db;
        b.put(cut(Part::Eq, 0, 294, 113, 19), 86.0, 17.0);
        let pre = self.settings.eq.preamp_db / MAX_DB;
        b.put(
            cut(Part::Eq, 0, 314, 113, 1),
            86.0,
            17.0 + (9.0 - pre * 9.0).round(),
        );
        let mut last = None;
        for i in 0..109 {
            // bantlar arası yumuşak geçiş
            let f = i as f32 / 108.0 * 9.0;
            let (n, t) = (f as usize, f.fract());
            let t = t * t * (3.0 - 2.0 * t);
            let db = gains[n] + (gains[(n + 1).min(9)] - gains[n]) * t;
            let y = (9.0 - db / MAX_DB * 9.0).round().clamp(0.0, 18.0);
            let (a, z) = match last {
                Some(l) if l < y => (l, y),
                Some(l) => (y, l),
                None => (y, y),
            };
            for row in a as usize..=z as usize {
                b.put(
                    cut(Part::Eq, 115, 294 + row, 1, 1),
                    88.0 + i as f32,
                    17.0 + row as f32,
                );
            }
            last = Some(y);
        }
        // sürgüler: ön ses ve on bant
        for i in 0..11usize {
            let x = if i == 0 {
                21.0
            } else {
                78.0 + 18.0 * (i - 1) as f32
            };
            let db = if i == 0 {
                self.settings.eq.preamp_db
            } else {
                gains[i - 1]
            };
            let f = ((db / MAX_DB + 1.0) / 2.0).clamp(0.0, 1.0);
            let k = (f * 27.0).round() as usize;
            b.put(
                cut(Part::Eq, 13 + k % 14 * 15, 164 + k / 14 * 65, 14, 63),
                x,
                38.0,
            );
            let r = b.sense(&format!("eq{i}"), x, 38.0, 14.0, 63.0, Sense::click_and_drag());
            let held = r.is_pointer_button_down_on();
            b.put(
                cut(Part::Eq, 0, if held { 176 } else { 164 }, 11, 11),
                x + 1.0,
                38.0 + ((1.0 - f) * 51.0).round(),
            );
            let set = if r.double_clicked() {
                Some(0.0)
            } else {
                r.interact_pointer_pos().filter(|_| held).map(|p| {
                    let f = 1.0 - ((p.y - b.at.y) / b.k - 38.0 - 5.5) / 51.0;
                    let db = (f.clamp(0.0, 1.0) * 2.0 - 1.0) * MAX_DB;
                    if db.abs() < 0.5 {
                        0.0
                    } else {
                        db
                    }
                })
            };
            if let Some(db) = set {
                let e = &mut self.settings.eq;
                e.enabled = true;
                let name = if i == 0 {
                    e.preamp_db = db;
                    "PRE".to_owned()
                } else {
                    e.gains_db[i - 1] = db;
                    format!("{}HZ", crate::eq::BAND_LABELS[i - 1])
                };
                self.eq_changed();
                self.deck_say(format!("EQ: {name} {db:+.1} DB"));
            }
            if r.drag_stopped() || r.clicked() || r.double_clicked() {
                self.save_settings();
            }
        }
    }

    // ---------------------------------------------------------------- sıra

    fn deck_list(&mut self, b: &Board) {
        let high = self.list_high();
        let h = high as f32;
        let t = if self.was_focused { 0 } else { 21 };
        let p = |x: usize, y: usize, w: usize, h: usize| cut(Part::List, x, y, w, h);
        // çerçeve: köşeler sabit, araları döşenir
        for (from, to) in [(25, 87), (187, 250)] {
            let mut x = from;
            while x < to {
                let w = 25.min(to - x);
                b.put(p(127, t, w, 20), x as f32, 0.0);
                x += w;
            }
        }
        b.put(p(0, t, 25, 20), 0.0, 0.0);
        b.put(p(26, t, 100, 20), 87.0, 0.0);
        b.put(p(153, t, 25, 20), 250.0, 0.0);
        for k in 0..(high - 58) / STEP {
            let y = (20 + k * STEP) as f32;
            b.put(p(0, 42, 12, 29), 0.0, y);
            b.put(p(31, 42, 20, 29), 255.0, y);
        }
        b.put(p(0, 72, 125, 38), 0.0, h - 38.0);
        b.put(p(126, 72, 150, 38), 125.0, h - 38.0);
        let close = t!("Sırayı kapat", "Close the queue");
        if b.corner("list_close", p(52, 42, 9, 9), 264.0, 3.0, close) {
            self.settings.skin_list = false;
            self.save_settings();
            return self.fit_mini();
        }
        let shade = b.sense("list_shade", 254.0, 3.0, 9.0, 9.0, Sense::click());
        if shade.on_hover_text(close).clicked() {
            self.settings.skin_list = false;
            self.save_settings();
            return self.fit_mini();
        }
        self.deck_rows(b, h);
        self.deck_list_foot(b, h);
    }

    fn deck_rows(&mut self, b: &Board, h: f32) {
        let area = b.rect(12.0, 20.0, 243.0, h - 58.0);
        let c = b.skin.colors.clone();
        b.q.rect_filled(area, 0.0, c.back);
        let (n, rows) = (self.queue.len(), (h as usize - 58) / ROW);
        let most = n.saturating_sub(rows) as f32;
        // çalan parça değişince görünür kalsın
        if self.deck.follow != self.cur {
            self.deck.follow = self.cur;
            if let Some(i) = self.cur {
                let i = i as f32;
                if i < self.deck.top || i >= self.deck.top + rows as f32 {
                    self.deck.top = i - 2.0;
                }
            }
        }
        if b.ui.rect_contains_pointer(area) {
            let w = b.ui.input(|i| i.smooth_scroll_delta.y);
            self.deck.top -= w / (ROW as f32 * b.k);
        }
        self.deck.top = self.deck.top.clamp(0.0, most);
        let first = self.deck.top.round() as usize;
        let hit = b.sense("rows", 12.0, 20.0, 243.0, h - 58.0, Sense::click());
        let over = hit.hover_pos().or(hit.interact_pointer_pos()).map(|p| {
            let row = ((p.y - area.top()) / (ROW as f32 * b.k)).max(0.0) as usize;
            first + row
        });
        let over = over.filter(|i| *i < n && *i < first + rows);
        let font = theme::regular(9.0 * b.k);
        let q = b.q.with_clip_rect(area);
        for (row, i) in (first..n.min(first + rows)).enumerate() {
            let t = &self.queue[i];
            let r = b.rect(12.0, 20.0 + (row * ROW) as f32, 243.0, ROW as f32);
            if self.deck.sel == Some(i) {
                q.rect_filled(r, 0.0, c.selected);
            }
            let ink = match (self.cur == Some(i), t.is_playable()) {
                (true, _) => c.current,
                (_, false) => theme::mix(c.normal, c.back, 0.5),
                _ => c.normal,
            };
            let time = q.text(
                r.right_center() - vec2(3.0 * b.k, 0.0),
                Align2::RIGHT_CENTER,
                fmt_time(t.duration_ms()),
                font.clone(),
                ink,
            );
            let name = format!("{}. {} - {}", i + 1, t.artist(), t.title());
            let w = time.left() - r.left() - 8.0 * b.k;
            let g = one_line(b.ui, &name, font.clone(), ink, w);
            let at = pos2(r.left() + 2.0 * b.k, r.center().y - g.size().y / 2.0);
            q.galley(at, g, ink);
        }
        if hit.clicked() {
            self.deck.sel = over;
        }
        if let Some(i) = over.filter(|_| hit.double_clicked()) {
            if !self.jam_locked() {
                self.start(i);
            }
        }
        // kaydırma çubuğu
        let (y0, room) = (20.0, h - 58.0 - 18.0);
        let bar = b.sense("scroll", 259.0, y0, 10.0, h - 58.0, Sense::click_and_drag());
        if let Some(p) = bar
            .interact_pointer_pos()
            .filter(|_| bar.is_pointer_button_down_on())
        {
            let f = ((p.y - b.at.y) / b.k - y0 - 9.0) / room.max(1.0);
            self.deck.top = f.clamp(0.0, 1.0) * most;
        }
        let f = if most > 0.0 { self.deck.top / most } else { 0.0 };
        let x = if bar.is_pointer_button_down_on() { 61 } else { 52 };
        b.put(cut(Part::List, x, 53, 8, 18), 260.0, y0 + (f * room).round());
    }

    /// Alt şerit: listeye işler, süreler, küçük çalma düğmeleri, boy tutamağı
    fn deck_list_foot(&mut self, b: &Board, h: f32) {
        let y = h - 38.0;
        let key = |id: &str, x: f32, tip: &str| {
            let r = b.sense(id, x, y + 8.0, 22.0, 18.0, Sense::click());
            r.on_hover_text(tip).clicked()
        };
        if key("l_add", 14.0, t!("Şarkı ara ve ekle", "Search and add songs")) {
            return self.toggle_finder(Default::default());
        }
        if key(
            "l_rem",
            43.0,
            t!("Seçileni sıradan çıkar", "Remove the selected one"),
        ) {
            if let Some(i) = self.deck.sel.filter(|i| Some(*i) != self.cur) {
                self.remove_from_queue(i);
                self.deck.sel = (!self.queue.is_empty()).then(|| i.min(self.queue.len() - 1));
            }
        }
        if key("l_sel", 72.0, t!("Çalana git", "Go to the playing one")) {
            self.deck.sel = self.cur;
            self.deck.follow = None;
            self.deck.top = self.cur.map_or(0.0, |i| i as f32 - 2.0);
        }
        if key("l_misc", 101.0, t!("Karıştır", "Shuffle")) {
            let on = !self.shuffle;
            self.set_shuffle(on);
        }
        if key(
            "l_list",
            231.0,
            t!("Sırayı listeme kaydet", "Save the queue as a playlist"),
        ) && !self.queue.is_empty()
        {
            let day = (super::pages::now_unix() + crate::stats::local_offset()).div_euclid(86_400);
            let (_, m, d) = crate::util::civil(day);
            let name = tf!("Sıra, {}", "Queue, {}", super::card::date_text(m, d));
            let list = self.queue.to_vec();
            self.create_local(name.clone(), list);
            self.deck_say(tf!("“{}” KAYDEDİLDİ", "SAVED “{}”", name));
        }
        // süreler
        let all: u64 = self.queue.iter().map(|t| t.duration_ms()).sum();
        let sel = self
            .deck
            .sel
            .and_then(|i| self.queue.get(i))
            .map_or(0, |t| t.duration_ms());
        let text = format!("{}/{}", fmt_time(sel), fmt_time(all));
        let clip = b.rect(131.0, y + 9.0, 84.0, 8.0);
        b.write(&text, 132.0, y + 10.0, clip, 6.4);
        let now = fmt_time(self.pos_ms());
        let clip = b.rect(188.0, y + 22.0, 30.0, 8.0);
        let x = 216.0 - width(b, &now, 6.4);
        b.write(&now, x, y + 23.0, clip, 6.4);
        // önceki, çal, duraklat, durdur, sonraki, tam pencere
        for (i, id) in ["m_prev", "m_play", "m_pause", "m_stop", "m_next", "m_eject"]
            .into_iter()
            .enumerate()
        {
            let r = b.sense(id, 128.0 + i as f32 * 10.0, y + 21.0, 10.0, 9.0, Sense::click());
            if !r.clicked() {
                continue;
            }
            match i {
                0 => self.prev(),
                1 if !self.is_playing() => self.toggle(),
                2 => self.toggle(),
                3 => {
                    if self.is_playing() {
                        self.toggle();
                    }
                    self.seek_ms(0);
                }
                4 => self.next(false),
                5 => return self.set_mini(false),
                _ => {}
            }
        }
        // sağ alt köşeden tutup uzat
        let r = b.sense("grip", 255.0, y + 18.0, 20.0, 20.0, Sense::drag());
        let r = r.on_hover_cursor(egui::CursorIcon::ResizeVertical);
        let at = b.ui.input(|i| i.pointer.latest_pos()).map_or(0.0, |p| p.y);
        if r.drag_started() {
            self.deck.grip = Some((at, self.settings.skin_rows));
        }
        if let Some((from, rows)) = self.deck.grip {
            let d = ((at - from) / (STEP as f32 * b.k)).round() as i32;
            let to = (rows as i32 + d).clamp(0, 14) as u8;
            if to != self.settings.skin_rows {
                self.settings.skin_rows = to;
                self.fit_mini();
            }
            if !r.dragged() {
                self.deck.grip = None;
                self.save_settings();
            }
        }
    }

    // ---------------------------------------------------------------- ayarlar

    /// Ayarlardaki deri kartları
    pub(super) fn skin_cards(&mut self, ui: &mut egui::Ui) {
        if !self.deck.asked {
            self.deck.asked = true;
            self.spawn(|| {
                let own = Skin::own();
                let first = (OWN.to_owned(), "RustCloud".to_owned(), image(&own.portrait()));
                let rest = installed().into_iter().filter_map(|p| {
                    let name = stem(&p);
                    let s = Skin::read(&name, &std::fs::read(&p).ok()?).ok()?;
                    let file = p.file_name()?.to_string_lossy().into_owned();
                    Some((file, name, image(&s.portrait())))
                });
                Msg::SkinPics(std::iter::once(first).chain(rest).collect())
            });
        }
        let p = theme::p();
        let Some(pics) = self.deck.pics.clone() else {
            ui.spinner();
            return;
        };
        let (mut wear, mut drop) = (None, None);
        let size = vec2(198.0, 84.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 10.0);
            let none = (
                String::new(),
                t!("Kendi görünümü", "Its own look").to_owned(),
                None,
            );
            let all = pics.into_iter().map(|(k, n, t)| (k, n, Some(t)));
            for (key, name, tex) in std::iter::once(none).chain(all) {
                let (r, resp) = ui.allocate_exact_size(size + vec2(0.0, 24.0), Sense::click());
                let pic = Rect::from_min_size(r.min, size);
                let on = self.settings.skin == key;
                let rad = theme::r(3.0, 8.0);
                match &tex {
                    Some(t) => egui::Image::new((t.id(), size)).rounding(rad).paint_at(ui, pic),
                    None => mini_sketch(ui.painter(), pic, rad),
                }
                let edge = match (on, resp.hovered()) {
                    (true, _) => egui::Stroke::new(2.0_f32, p.accent),
                    (_, true) => egui::Stroke::new(1.0_f32, p.faint),
                    _ => egui::Stroke::new(1.0_f32, p.outline),
                };
                ui.painter().rect_stroke(pic.expand(1.5), rad + 1.5, edge);
                let c = if on { p.text } else { p.secondary };
                let g = one_line(ui, &name, theme::regular(12.5), c, size.x);
                let at = pos2(pic.center().x - g.size().x / 2.0, pic.bottom() + 6.0);
                ui.painter().galley(at, g, c);
                if resp.hovered() && !key.is_empty() && key != OWN {
                    let x = Rect::from_center_size(pic.right_top() + vec2(-13.0, 13.0), vec2(20.0, 20.0));
                    ui.painter()
                        .circle_filled(x.center(), 10.0, Color32::from_black_alpha(190));
                    let id = ui.id().with(("skin_x", &key));
                    let b = widgets::hit_icon(ui, x, id, crate::icons::Icon::Close, Color32::WHITE, p.accent);
                    if b.on_hover_text(t!("Bu deriyi sil", "Delete this skin")).clicked() {
                        drop = Some(key);
                        continue;
                    }
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    wear = Some(key);
                }
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if widgets::pill(ui, t!("Deri bul", "Find skins"), false)
                .on_hover_text(t!(
                    "Winamp Skin Museum: beğendiğini indir, dosyayı bu pencereye bırak",
                    "Winamp Skin Museum: download one you like and drop the file here"
                ))
                .clicked()
            {
                self.ctx.open_url(egui::OpenUrl::new_tab(MUSEUM));
            }
            if widgets::pill(ui, t!("Mini oynatıcıyı aç", "Open the mini player"), false).clicked() {
                self.set_mini(true);
            }
        });
        if let Some(k) = drop {
            if let Some(d) = dir() {
                let _ = std::fs::remove_file(d.join(&k));
            }
            if let Some(list) = &mut self.deck.pics {
                list.retain(|x| x.0 != k);
            }
            if self.settings.skin == k {
                self.wear_skin(OWN);
            }
        } else if let Some(k) = wear {
            self.wear_skin(&k);
        }
    }

    pub(super) fn skin_pics(&mut self, list: Vec<(String, String, ColorImage)>) {
        let up = |(file, name, img): (String, String, ColorImage)| {
            let t = self
                .ctx
                .load_texture(format!("skin_pic_{file}"), img, egui::TextureOptions::LINEAR);
            (file, name, t)
        };
        let list = list.into_iter().map(up).collect();
        self.deck.pics = Some(list);
    }
}

/// Derisiz mini oynatıcının küçük resmi
fn mini_sketch(q: &egui::Painter, r: Rect, rad: f32) {
    let p = theme::p();
    q.rect_filled(r, rad, p.bar);
    let art = Rect::from_min_size(r.min + vec2(14.0, 20.0), vec2(44.0, 44.0));
    widgets::dgradient(q, art, p.accent, theme::darken(p.accent, 0.5));
    for (y, w, c) in [(30.0, 52.0, p.text), (42.0, 34.0, p.secondary)] {
        let bar = Rect::from_min_size(r.min + vec2(68.0, y), vec2(w, 5.0));
        q.rect_filled(bar, 2.5, c);
    }
    q.circle_filled(pos2(r.right() - 38.0, r.center().y), 12.0, p.text);
    let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - 3.0), r.max);
    q.rect_filled(foot.with_max_x(r.left() + r.width() * 0.4), 0.0, p.accent);
}
