//! Rust, app/phonelink.rs, "Telefon ve parti" penceresi — kumanda ve misafir karekodları, yayıncılar için "şimdi çalıyor"
//! kartının bağlantısı. Sunucu phone.rs'te; buradan durum bildirilir, telefondan gelen işler uygulanır.

use super::widgets::{self, one_line};
use super::{App, Repeat};
use crate::phone::{self, Event, Info, Keys, Role, Server};
use crate::qr::Qr;
use crate::remote::Cmd;
use crate::sc::Track;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Key, Rect, RichText, Sense, TextureHandle};
use std::collections::HashSet;
use std::net::Ipv4Addr;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const W: f32 = 440.0;
/// Karekod bu kadar açık kaldı ve kimse bağlanmadıysa ne yapılacağı yazılır
const HELP_AFTER: Duration = Duration::from_secs(25);

#[derive(Default)]
pub(super) struct PhoneLink {
    pub open: bool,
    tab: usize,
    server: Option<Server>,
    err: Option<String>,
    /// açılamadı: ayar değişene dek yeniden denenmesin
    failed: bool,
    rx: Option<Receiver<Event>>,
    addresses: Vec<(&'static str, Ipv4Addr)>,
    looked: Option<Instant>,
    picked: usize,
    qr: Option<(String, TextureHandle)>,
    /// karekod ne zamandır ekranda
    shown: Option<Instant>,
    info: Info,
    /// beğenilenler en son kaç taneyken derlendi
    liked_of: (usize, usize),
    /// "kodu yenile" bir kez basıldı
    sure: bool,
    /// misafir karekodu bütün pencerede
    big: bool,
}

impl PhoneLink {
    /// Parçayı ekleyen misafirin adı
    pub fn added_by(&self, id: u64) -> Option<String> {
        self.server.as_ref()?.added_by(id)
    }

    /// Bağlı telefon var mı (üst çubuktaki simge)
    pub fn busy(&self) -> bool {
        let n = |r| self.server.as_ref().map_or(0, |s| s.open(r));
        n(Role::Host) + n(Role::Guest) > 0
    }
}

impl App {
    /// Her karede: sunucuyu ayara göre aç/kapat, durumu bildir, telefondan gelenleri uygula
    pub(super) fn phone_tick(&mut self) {
        let s = &self.settings;
        let outside = s.phone || s.party || self.race.on;
        let want = outside || s.card;
        if !want {
            self.phone.server = None;
            self.phone.failed = false;
            return;
        }
        let right = |x: &Server| x.local_only != outside;
        if !self.phone.server.as_ref().is_some_and(right) && !self.phone.failed {
            self.phone.server = None;
            self.start_phone(!outside);
        }
        self.phone_info();
        let events: Vec<Event> = self.phone.rx.iter().flat_map(|r| r.try_iter()).collect();
        for e in events {
            match e {
                Event::Joined(Role::Host) => {
                    self.notify(t!("Telefon bağlandı", "Phone connected"), false);
                }
                Event::Joined(_) => {}
                Event::Player { id, name } => self.race_joined(id, name),
                Event::Answer { id, q, k, at } => self.race_answer(id, q, k, at),
                Event::Added { title, by } => {
                    self.notify(tf!("{} sıraya ekledi: {}", "{} queued: {}", by, title), false);
                }
                Event::Like(t) => self.toggle_like(&t),
                Event::Shuffle(on) => self.set_shuffle(on),
                Event::Repeat(m) => {
                    self.repeat = Repeat::from_u8(m);
                    self.save_settings();
                }
            }
        }
    }

    fn start_phone(&mut self, local_only: bool) {
        if self.settings.phone_keys.fill() {
            self.save_settings();
        }
        let (tx, rx) = channel();
        let (player, cont) = (self.player.clone(), self.cont.shared.clone());
        let run = Mutex::new(
            self.desktop
                .remote_handler(self.ctx.clone(), player.clone(), cont.clone()),
        );
        let (tx, ctx, ctx2) = (Mutex::new(tx), self.ctx.clone(), self.ctx.clone());
        let deps = phone::Deps {
            sc: self.sc.clone(),
            player,
            cont,
            volume: self.desktop.volume_cell(),
            run: Box::new(move |c: Cmd| {
                if let Ok(f) = run.lock() {
                    f(c);
                }
            }),
            tell: Box::new(move |e| {
                if let Ok(t) = tx.lock() {
                    let _ = t.send(e);
                }
                ctx.request_repaint();
            }),
            wake: Box::new(move || ctx2.request_repaint()),
        };
        self.phone_info();
        let keys = self.settings.phone_keys.clone();
        match Server::start(deps, keys, self.phone.info.clone(), local_only) {
            Ok(s) => {
                self.phone.server = Some(s);
                self.phone.rx = Some(rx);
                self.phone.err = None;
            }
            Err(e) => {
                self.phone.err = Some(e);
                self.phone.failed = true;
            }
        }
    }

    /// Sayfaların bilmesi gerekenler değiştiyse bildir
    fn phone_info(&mut self) {
        let of = (self.like_ids.len(), self.liked.len());
        let liked = if self.phone.liked_of == of && !self.phone.info.liked.is_empty() {
            self.phone.info.liked.clone()
        } else {
            self.phone.liked_of = of;
            let all: HashSet<u64> = self.like_ids.union(&self.liked).copied().collect();
            Arc::new(all)
        };
        let [r, g, b, _] = theme::p().accent.to_array();
        let s = &self.settings;
        let info = Info {
            liked,
            shuffle: self.shuffle,
            color: [r, g, b],
            party: s.party,
            remote: s.phone,
            race: self.race.on,
            hide_explicit: s.hide_explicit,
            translate: s.lyrics_translate,
        };
        if info != self.phone.info {
            if let Some(x) = &self.phone.server {
                x.set_info(info.clone());
            }
            self.phone.info = info;
        }
    }

    pub(super) fn open_phone(&mut self, tab: usize) {
        self.phone.open = true;
        self.phone.tab = tab;
        self.phone.shown = None;
        self.phone.sure = false;
        self.phone.looked = None;
    }

    pub(super) fn phone_window(&mut self, ctx: &egui::Context) {
        if self.phone.big {
            self.party_screen(ctx);
            return;
        }
        if !self.phone.open {
            return;
        }
        // ağ değişmiş olabilir
        if self
            .phone
            .looked
            .map_or(true, |t| t.elapsed() > Duration::from_secs(4))
        {
            self.phone.looked = Some(Instant::now());
            self.phone.addresses = phone::addresses();
            self.phone.picked = self
                .phone
                .picked
                .min(self.phone.addresses.len().saturating_sub(1));
        }
        let mut open = !ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Window::new(t!("Telefon ve parti", "Phone and party"))
            .id(Id::new("phone"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(W);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let names = [
                        t!("Kumanda", "Remote"),
                        t!("Parti modu", "Party mode"),
                        t!("Yayın kartı", "Stream card"),
                    ];
                    for (i, name) in names.into_iter().enumerate() {
                        if widgets::chip(ui, name, self.phone.tab == i).clicked() {
                            self.open_phone(i);
                        }
                    }
                });
                ui.add_space(12.0);
                // alçak pencerede taşmasın
                let list = egui::ScrollArea::vertical()
                    .id_salt("phone")
                    .auto_shrink([false, true])
                    .max_height(ctx.screen_rect().height() - 150.0);
                list.show(ui, |ui| match self.phone.tab {
                    0 => self.phone_tab(ui, Role::Host),
                    1 => self.phone_tab(ui, Role::Guest),
                    _ => self.card_tab(ui),
                });
                if let Some(e) = &self.phone.err {
                    ui.add_space(8.0);
                    ui.label(RichText::new(e).size(13.0).color(theme::p().accent));
                }
            });
        if !open {
            self.phone.open = false;
        }
        ctx.request_repaint_after(Duration::from_millis(500)); // bağlanan sayısı
    }

    /// Kumanda ve parti sekmeleri: aynı düzen, ayrı karekod
    fn phone_tab(&mut self, ui: &mut egui::Ui, role: Role) {
        let p = theme::p();
        let host = role == Role::Host;
        let mut on = if host {
            self.settings.phone
        } else {
            self.settings.party
        };
        ui.label(
            RichText::new(if host {
                t!(
                    "Karekodu telefonunun kamerasıyla okut; çal, atla, ses, arama, sıra ve sözler telefonda. Kurulacak bir şey yok, aynı Wi-Fi yeterli.",
                    "Scan the code with your phone's camera to play, skip, search and read lyrics from it. Nothing to install; the same Wi-Fi is enough."
                )
            } else {
                t!(
                    "Misafirler karekodu okutup kendi telefonlarından şarkı ekler. Ses ve atlama sende kalır; kim ne ekledi sırada yazar.",
                    "Guests scan the code and add songs from their own phones. Volume and skipping stay with you, and the queue shows who added what."
                )
            })
            .size(13.0)
            .color(p.secondary),
        );
        ui.add_space(10.0);
        widgets::hrow(ui, 30.0, |ui| {
            let name = if host {
                t!("Telefondan kumanda", "Phone remote")
            } else {
                t!("Parti modu", "Party mode")
            };
            ui.label(RichText::new(name).font(theme::bold(14.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::toggle(ui, &mut on).changed() {
                    match host {
                        true => self.settings.phone = on,
                        false => self.settings.party = on,
                    }
                    self.phone.failed = false;
                    self.phone.shown = None;
                    self.save_settings();
                    self.phone_tick();
                }
            });
        });
        if !on {
            return;
        }
        let ip = self.phone.addresses.get(self.phone.picked).map(|a| a.1);
        let (Some(s), Some(ip)) = (&self.phone.server, ip) else {
            return;
        };
        ui.add_space(8.0);
        if ip.is_loopback() {
            let text = t!(
                "Bu bilgisayar bir ağa bağlı değil. Wi-Fi'ye ya da modeme bağlanınca karekod burada görünür.",
                "This computer isn't on a network. The code appears here once it is."
            );
            ui.label(RichText::new(text).color(p.secondary));
            return;
        }
        let (link, n) = (s.link(ip, role), s.open(role));
        if self.phone.addresses.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, (net, ip)) in self.phone.addresses.iter().enumerate() {
                    let name = if net.is_empty() {
                        ip.to_string()
                    } else {
                        (*net).to_owned()
                    };
                    if widgets::chip(ui, &name, self.phone.picked == i).clicked() {
                        self.phone.picked = i;
                    }
                }
            });
            ui.add_space(8.0);
        }
        let side = (ui.ctx().screen_rect().height() - 410.0).clamp(150.0, 236.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), side), Sense::hover());
        let code = Rect::from_center_size(row.center(), vec2(side, side));
        self.draw_qr(ui.painter(), code, &link);
        if !host {
            let resp = ui
                .interact(code, ui.id().with("qr"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("Tıkla: bütün ekranda göster", "Click to show it full screen"));
            self.phone.big = resp.clicked();
        }
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            let (text, c) = match (n, host) {
                (0, _) => (
                    t!("Kimse bağlı değil", "Nobody is connected").to_owned(),
                    p.secondary,
                ),
                (n, true) => (tf!("{} telefon bağlı", "{} phones connected", n), p.accent),
                (n, false) => (tf!("{} misafir bağlı", "{} guests connected", n), p.accent),
            };
            ui.label(RichText::new(text).size(13.0).color(c));
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if widgets::pill(ui, t!("Bağlantıyı kopyala", "Copy the link"), false).clicked() {
                self.copy(link.clone());
            }
            if !host && widgets::pill(ui, t!("Ekranda büyüt", "Show it big"), false).clicked() {
                self.phone.big = true;
            }
            self.renew_button(ui, role);
        });
        let since = *self.phone.shown.get_or_insert_with(Instant::now);
        ui.add_space(8.0);
        let text = if n == 0 && since.elapsed() > HELP_AFTER {
            t!(
                "Açılmıyor mu? Telefon mobil veride değil, bu bilgisayarla aynı Wi-Fi'de olsun. Windows güvenlik duvarı sorduysa “Özel ağlar”a izin ver. Bazı modemlerin “misafir ağı” cihazların birbirini görmesini engeller.",
                "Not opening? Make sure the phone is on this Wi-Fi, not mobile data. If the Windows firewall asked, allow “Private networks”. Some routers' guest networks keep devices from seeing each other."
            )
        } else {
            t!(
                "Windows ilk seferde ağ izni sorarsa izin ver. Bu bağlantıya sahip olan ve aynı ağda olan herkes kullanabilir.",
                "If Windows asks for network permission the first time, allow it. Anyone with this link on your network can use it."
            )
        };
        ui.label(RichText::new(text).size(12.0).color(p.secondary));
    }

    /// Eski karekodları geçersiz kılan düğme; ikinci basışta yapar
    fn renew_button(&mut self, ui: &mut egui::Ui, role: Role) {
        let label = if self.phone.sure {
            t!("Emin misin? Bağlananlar düşer", "Sure? It disconnects everyone")
        } else {
            t!("Yeni kod", "New code")
        };
        if !widgets::pill(ui, label, false)
            .on_hover_text(t!(
                "Eski karekod ve bağlantı artık çalışmaz",
                "The old code and link stop working"
            ))
            .clicked()
        {
            return;
        }
        if !std::mem::replace(&mut self.phone.sure, true) {
            return;
        }
        self.phone.sure = false;
        let new = Keys::fresh();
        let k = &mut self.settings.phone_keys;
        match role {
            Role::Host => k.host = new.host,
            Role::Guest => k.guest = new.guest,
            Role::Card => k.card = new.card,
            Role::Player => k.game = new.game,
        }
        if let Some(s) = &self.phone.server {
            s.set_keys(k.clone());
        }
        self.save_settings();
    }

    /// Karekod beyaz zeminde: koyu temada da okunur
    /// Yarış karekodundaki bağlantı; birkaç ağ varsa `picked` sıradakine geçer
    pub(super) fn race_link(&mut self, next: bool) -> Option<(String, usize)> {
        let old = |t: Instant| t.elapsed() > Duration::from_secs(4);
        if self.phone.looked.map_or(true, old) {
            self.phone.looked = Some(Instant::now());
            self.phone.addresses = phone::addresses();
        }
        let n = self.phone.addresses.len();
        if next {
            self.phone.picked += 1;
        }
        self.phone.picked %= n.max(1);
        let ip = self.phone.addresses.get(self.phone.picked)?.1;
        Some((self.phone.server.as_ref()?.link(ip, Role::Player), n))
    }

    pub(super) fn race_tell(&self, v: &serde_json::Value) {
        if let Some(s) = &self.phone.server {
            s.show_race(v);
        }
    }

    pub(super) fn phone_error(&self) -> Option<String> {
        self.phone.err.clone()
    }

    pub(super) fn draw_qr(&mut self, q: &egui::Painter, r: Rect, link: &str) {
        q.rect_filled(r, theme::r(4.0, 18.0), Color32::WHITE);
        if self.phone.qr.as_ref().map(|q| q.0.as_str()) != Some(link) {
            let Some(code) = Qr::new(link) else { return };
            let n = code.size;
            let px = (0..n * n)
                .map(|i| match code.at(i % n, i / n) {
                    true => Color32::from_rgb(16, 16, 18),
                    false => Color32::WHITE,
                })
                .collect();
            let img = egui::ColorImage {
                size: [n, n],
                pixels: px,
            };
            let tex = self.ctx.load_texture("qr", img, egui::TextureOptions::NEAREST);
            self.phone.qr = Some((link.to_owned(), tex));
        }
        if let Some((_, tex)) = &self.phone.qr {
            // çevresinde dört birimlik boşluk
            let n = tex.size()[0] as f32;
            let inner = r.shrink(r.width() * 4.0 / (n + 8.0));
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            q.image(tex.id(), inner, uv, Color32::WHITE);
        }
    }

    /// Partide televizyona ya da monitöre yansıtılacak dev karekod
    fn party_screen(&mut self, ctx: &egui::Context) {
        let p = theme::p();
        let ip = self.phone.addresses.get(self.phone.picked).map(|a| a.1);
        let link = match (&self.phone.server, ip) {
            (Some(s), Some(ip)) if self.settings.party => s.link(ip, Role::Guest),
            _ => {
                self.phone.big = false;
                return;
            }
        };
        let screen = ctx.screen_rect();
        let now = self.current().cloned();
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Area::new(Id::new("party_qr"))
            .fixed_pos(screen.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(screen, Sense::click());
                close |= resp.clicked();
                let q = ui.painter().clone();
                q.rect_filled(
                    screen,
                    0.0,
                    theme::fade(theme::mix(p.bg, Color32::BLACK, 0.35), 0.97),
                );
                let side = (screen.height() * 0.56).min(screen.width() * 0.6);
                let c = pos2(screen.center().x, screen.center().y);
                let code = Rect::from_center_size(c, vec2(side, side));
                let head = (screen.height() * 0.058).clamp(24.0, 64.0);
                q.text(
                    pos2(c.x, code.top() - head * 0.7),
                    Align2::CENTER_BOTTOM,
                    t!("Şarkını sıraya ekle", "Add your song"),
                    theme::bold(head),
                    p.text,
                );
                self.draw_qr(&q, code, &link);
                if let Some(t) = now {
                    let text = tf!("Şimdi: {} — {}", "Now: {} — {}", t.title(), t.artist());
                    let g = one_line(
                        ui,
                        &text,
                        theme::regular(head * 0.45),
                        p.secondary,
                        screen.width() * 0.8,
                    );
                    let at = pos2(c.x - g.size().x / 2.0, code.bottom() + head * 0.6);
                    q.galley(at, g, p.secondary);
                }
            });
        if close {
            self.phone.big = false;
        }
    }

    /// OBS'ye eklenen "şimdi çalıyor" kartı
    fn card_tab(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        ui.label(
            RichText::new(t!(
                "Yayın yapıyorsan: OBS'de “Tarayıcı” kaynağı ekle, bağlantıyı yapıştır. Kapak, şarkı ve sanatçı saydam zeminde görünür, şarkı değişince kendi yenilenir.",
                "For streamers: add a “Browser” source in OBS and paste the link. The cover, song and artist show on a clear background and update by themselves."
            ))
            .size(13.0)
            .color(p.secondary),
        );
        ui.add_space(10.0);
        let mut on = self.settings.card;
        widgets::hrow(ui, 30.0, |ui| {
            let name = t!("Yayın kartı", "Stream card");
            ui.label(RichText::new(name).font(theme::bold(14.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::toggle(ui, &mut on).changed() {
                    self.settings.card = on;
                    self.phone.failed = false;
                    self.save_settings();
                    self.phone_tick();
                }
            });
        });
        if !on {
            return;
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let names = [
                t!("Kart", "Card"),
                t!("Şerit", "Strip"),
                t!("Yalnız yazı", "Text only"),
            ];
            for (i, name) in names.into_iter().enumerate() {
                if widgets::chip(ui, name, self.settings.card_look == i as u8 + 1).clicked() {
                    self.settings.card_look = i as u8 + 1;
                    self.save_settings();
                }
            }
        });
        ui.add_space(10.0);
        let (r, _) = ui.allocate_exact_size(vec2(W, 128.0), Sense::hover());
        self.card_preview(ui, r);
        ui.add_space(8.0);
        widgets::hrow(ui, 28.0, |ui| {
            if widgets::toggle(ui, &mut self.settings.card_hide).changed() {
                self.save_settings();
            }
            let text = t!("Müzik durunca gizlensin", "Hide when the music stops");
            ui.label(RichText::new(text).color(p.text));
        });
        ui.add_space(10.0);
        let Some(s) = &self.phone.server else { return };
        let look = self.settings.card_look;
        let link = format!(
            "{}.{look}.{}",
            s.link(Ipv4Addr::LOCALHOST, Role::Card),
            u8::from(self.settings.card_hide)
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if widgets::accent_button(ui, t!("Bağlantıyı kopyala", "Copy the link")).clicked() {
                self.copy(link);
            }
            self.renew_button(ui, Role::Card);
        });
        ui.add_space(8.0);
        let size = if look == 1 { "600 × 160" } else { "600 × 80" };
        let text = tf!(
            "OBS'de genişlik × yükseklik: {}. Yayını başka bir bilgisayardan yapıyorsan bağlantıdaki 127.0.0.1 yerine bu bilgisayarın adresini yaz ve kumandayı da aç.",
            "Width × height in OBS: {}. If you stream from another computer, replace 127.0.0.1 with this computer's address and turn the remote on too.",
            size
        );
        ui.label(RichText::new(text).size(12.0).color(p.secondary));
    }

    /// Kartın yayında nasıl görüneceği
    fn card_preview(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = theme::p();
        let q = ui.painter().clone();
        // saydamlığı anlatan damalı zemin
        q.rect_filled(r, 12.0, Color32::from_gray(58));
        let cell = 16.0;
        for y in 0..(r.height() / cell) as i32 {
            for x in 0..(r.width() / cell) as i32 {
                if (x + y) % 2 == 0 {
                    let min = r.min + vec2(x as f32, y as f32) * cell;
                    let c = Rect::from_min_size(min, vec2(cell, cell)).intersect(r.shrink(3.0));
                    q.rect_filled(c, 0.0, Color32::from_gray(66));
                }
            }
        }
        let track: Option<Track> = self.current().cloned();
        let (title, artist) = match &track {
            Some(t) => (t.title().to_owned(), t.artist().to_owned()),
            None => (
                t!("Şarkının adı", "Song title").to_owned(),
                t!("Sanatçı", "Artist").to_owned(),
            ),
        };
        let look = self.settings.card_look;
        let (h, art) = match look {
            1 => (92.0, 70.0),
            2 => (46.0, 32.0),
            _ => (56.0, 0.0),
        };
        let card = Rect::from_center_size(r.center(), vec2(r.width() - 40.0, h));
        if look != 3 {
            q.rect_filled(
                card,
                if look == 1 { 16.0 } else { 10.0 },
                Color32::from_black_alpha(215),
            );
            let a = Rect::from_min_size(
                pos2(card.left() + 11.0, card.center().y - art / 2.0),
                vec2(art, art),
            );
            let tex = track
                .as_ref()
                .and_then(|t| t.art_url("t300x300"))
                .and_then(|u| self.art_tex(&u));
            widgets::art(ui, a, tex, track.as_ref().map_or(7, |t| t.id), 8.0, false);
        }
        let x = card.left() + if look == 3 { 6.0 } else { art + 24.0 };
        let w = card.right() - x - 16.0;
        let dim = Color32::from_gray(200);
        if look == 2 {
            let g = one_line(ui, &title, theme::bold(15.0), Color32::WHITE, w * 0.6);
            let next = x + g.size().x + 10.0;
            q.galley(pos2(x, card.center().y - g.size().y / 2.0), g, Color32::WHITE);
            let g = one_line(
                ui,
                &artist,
                theme::regular(13.0),
                dim,
                (card.right() - next - 12.0).max(10.0),
            );
            q.galley(pos2(next, card.center().y - g.size().y / 2.0), g, dim);
            let line =
                Rect::from_min_size(card.left_bottom() - vec2(0.0, 3.0), vec2(card.width() * 0.4, 3.0));
            q.rect_filled(line, 0.0, p.accent);
            return;
        }
        let y = card.center().y - if look == 1 { 27.0 } else { 22.0 };
        let g = one_line(ui, &title, theme::bold(18.0), Color32::WHITE, w);
        q.galley(pos2(x, y), g, Color32::WHITE);
        let g = one_line(ui, &artist, theme::regular(14.0), dim, w);
        q.galley(pos2(x, y + 23.0), g, dim);
        if look == 1 {
            let line = Rect::from_min_size(pos2(x, y + 50.0), vec2(w, 4.0));
            q.rect_filled(line, 2.0, Color32::from_white_alpha(56));
            q.rect_filled(Rect::from_min_size(line.min, vec2(w * 0.4, 4.0)), 2.0, p.accent);
        }
    }

    /// Üst çubuktaki telefon simgesi: açıksa vurgu renginde
    pub(super) fn phone_on(&self) -> bool {
        self.phone.busy()
    }

    /// Küçük etiket: "Ayşe ekledi"
    pub(super) fn added_tag(&self, id: u64) -> Option<String> {
        self.phone
            .added_by(id)
            .map(|n| tf!("{} ekledi", "added by {}", n))
    }
}
