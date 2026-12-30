//! Rust, app/together.rs, "Birlikte dinle" penceresi ve eşitleme — ev sahibinin çaldığı konukta aynı anda çalar.
//! Bağlantı katmanı jam.rs'te; buradan yalnızca parça kimliği, konum ve oynat/duraklat geçer.

use super::widgets;
use super::{App, Msg};
use crate::icons::{self, Icon};
use crate::jam::{self, Event, Guest, Host, State};
use crate::sc::Track;
use crate::theme;
use eframe::egui::{self, vec2, Align2, Rect, RichText, Sense};
use std::net::SocketAddr;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Bu kadar kayınca konuk sarar; altındaki farklar duyulmaz ve sürekli sarmak daha rahatsız eder
const DRIFT_MS: u64 = 900;
const PUBLISH_EVERY: Duration = Duration::from_secs(4);

enum Role {
    Host {
        host: Host,
        /// (ağ adı, kod): yerel ağ ve açık VPN'ler için ayrı kod
        codes: Vec<(&'static str, String)>,
        shown: usize,
        last: State,
        sent: Instant,
    },
    Guest {
        guest: Guest,
        /// bağlanınca ev sahibinin adı
        name: Option<String>,
        /// son durum ve alındığı an
        state: Option<(State, Instant)>,
        /// yüklenmekte olan parça
        fetching: Option<u64>,
        /// sarma hemen etkisini göstermediği için kısa bekleme
        settle: Instant,
    },
}

#[derive(Default)]
pub(super) struct Jam {
    pub open: bool,
    role: Option<Role>,
    rx: Option<Receiver<Event>>,
    people: Vec<String>,
    code_in: String,
    err: Option<String>,
    seq: u64,
}

impl Jam {
    pub fn active(&self) -> bool {
        self.role.is_some()
    }

    pub fn is_guest(&self) -> bool {
        matches!(self.role, Some(Role::Guest { .. }))
    }

    pub fn is_host(&self) -> bool {
        matches!(self.role, Some(Role::Host { .. }))
    }
}

/// Ev sahibinin şu anki konumu
fn host_pos(s: &State, seen: Instant) -> u64 {
    s.pos_ms
        + if s.playing {
            seen.elapsed().as_millis() as u64
        } else {
            0
        }
}

impl App {
    fn jam_name(&self) -> String {
        let n = self.settings.jam_name.trim();
        if !n.is_empty() {
            return n.to_owned();
        }
        self.me
            .as_ref()
            .map(|m| m.username.clone())
            .unwrap_or_else(|| t!("Misafir", "Guest").to_owned())
    }

    fn jam_notify(&mut self) -> jam::Notify {
        let (tx, rx) = channel();
        self.jam.rx = Some(rx);
        let (tx, ctx) = (Mutex::new(tx), self.ctx.clone());
        Arc::new(move |e| {
            if let Ok(t) = tx.lock() {
                let _ = t.send(e);
            }
            ctx.request_repaint();
        })
    }

    fn jam_host(&mut self) {
        let notify = self.jam_notify();
        match Host::start(&self.jam_name(), notify) {
            Ok(host) => {
                host.set_allow_add(self.settings.jam_guests_add);
                let codes = jam::addresses()
                    .into_iter()
                    .map(|(net, ip)| (net, host.code(ip)))
                    .collect();
                self.jam.people = vec![self.jam_name()];
                self.jam.err = None;
                self.jam.role = Some(Role::Host {
                    host,
                    codes,
                    shown: 0,
                    last: State::default(),
                    sent: Instant::now(),
                });
            }
            Err(e) => self.jam.err = Some(e),
        }
    }

    fn jam_join(&mut self) {
        let Some((ip, port, key)) = jam::decode(&self.jam.code_in) else {
            self.jam.err = Some(
                t!(
                    "Kod hatalı görünüyor; harfleri kontrol et",
                    "That code looks wrong; check the letters"
                )
                .into(),
            );
            return;
        };
        let notify = self.jam_notify();
        match Guest::join(SocketAddr::from((ip, port)), key, &self.jam_name(), notify) {
            Ok(guest) => {
                self.jam.err = None;
                self.jam.people.clear();
                self.jam.role = Some(Role::Guest {
                    guest,
                    name: None,
                    state: None,
                    fetching: None,
                    settle: Instant::now(),
                });
            }
            Err(e) => self.jam.err = Some(e),
        }
    }

    fn jam_leave(&mut self) {
        self.jam.role = None;
        self.jam.rx = None;
        self.jam.people.clear();
    }

    /// Konukken yönetim ev sahibindedir; true dönerse işlem yapılmaz
    pub(super) fn jam_locked(&mut self) -> bool {
        if !self.jam.is_guest() {
            return false;
        }
        self.notify(
            t!(
                "Birlikte dinlerken çalanı ev sahibi yönetir; ayrılmak için kişi simgesine bas",
                "The host controls playback while listening together; use the people icon to leave"
            ),
            false,
        );
        true
    }

    /// Konuk: parçayı ev sahibinin sırasına öner
    pub(super) fn jam_suggest(&mut self, t: &Track) -> bool {
        let Some(Role::Guest { guest, .. }) = &self.jam.role else {
            return false;
        };
        if t.is_file() {
            self.jam_only_here();
            return true;
        }
        guest.add(t.id);
        self.notify(
            tf!(
                "“{}” ev sahibine önerildi",
                "Suggested “{}” to the host",
                t.title()
            ),
            false,
        );
        true
    }

    /// Her karede: gelen olaylar, ev sahibiysek yayın, konuksak eşitleme
    pub(super) fn jam_tick(&mut self) {
        let events: Vec<Event> = self.jam.rx.iter().flat_map(|r| r.try_iter()).collect();
        for e in events {
            match e {
                Event::Joined(host) => {
                    if let Some(Role::Guest { name, .. }) = &mut self.jam.role {
                        *name = Some(host.clone());
                    }
                    self.notify(tf!("{} ile dinliyorsun", "Listening with {}", host), false);
                }
                Event::People(list) => self.jam.people = list,
                Event::State { state: s, seen } => {
                    if let Some(Role::Guest { state, .. }) = &mut self.jam.role {
                        *state = Some((s, seen));
                    }
                }
                Event::Add { track, by } => {
                    let (sc, seq) = (self.sc.clone(), self.jam.seq);
                    self.spawn(move || Msg::JamTrack {
                        seq,
                        by: Some(by),
                        res: sc.track_by_id(track),
                    });
                }
                Event::Closed(why) => {
                    self.jam_leave();
                    self.jam.err = Some(why.clone());
                    self.notify(
                        tf!("Birlikte dinleme bitti: {}", "Listening together ended: {}", why),
                        true,
                    );
                }
            }
        }
        match &self.jam.role {
            Some(Role::Host { .. }) => self.jam_publish(),
            Some(Role::Guest { .. }) => self.jam_follow(),
            None => {}
        }
    }

    /// Bilgisayardaki dosya odadakilere gönderilemez
    pub(super) fn jam_only_here(&mut self) {
        self.notify(
            t!(
                "Bu dosya yalnızca senin bilgisayarında, odadakiler duyamaz",
                "This file is only on your computer; the others can't hear it"
            ),
            false,
        );
    }

    fn jam_publish(&mut self) {
        let shared = |t: &&Track| !t.is_file();
        let now = State {
            track: self.current().filter(shared).map_or(0, |t| t.id),
            pos_ms: self.pos_ms(),
            playing: self.is_playing(),
            next: self
                .queue
                .iter()
                .skip(self.cur.map_or(0, |c| c + 1))
                .filter(shared)
                .take(5)
                .map(|t| t.id)
                .collect(),
        };
        let speed = self.settings.speed;
        let Some(Role::Host { host, last, sent, .. }) = &mut self.jam.role else {
            return;
        };
        // sarma: beklenen konumdan belirgin sapma
        let expect = last.pos_ms
            + if last.playing {
                (sent.elapsed().as_millis() as f32 * speed) as u64
            } else {
                0
            };
        let jumped = now.pos_ms.abs_diff(expect) > 700;
        if now.track != last.track
            || now.playing != last.playing
            || now.next != last.next
            || jumped
            || sent.elapsed() > PUBLISH_EVERY
        {
            host.publish(&now);
            *last = now;
            *sent = Instant::now();
        }
    }

    fn jam_follow(&mut self) {
        let (cur, loading, playing, pos) =
            (self.current_id(), self.loading, self.is_playing(), self.pos_ms());
        let seq = self.jam.seq;
        let Some(Role::Guest {
            state: Some((s, seen)),
            fetching,
            settle,
            ..
        }) = &mut self.jam.role
        else {
            return;
        };
        if s.track == 0 {
            return;
        }
        if cur != Some(s.track) {
            if *fetching != Some(s.track) {
                *fetching = Some(s.track);
                let (sc, id) = (self.sc.clone(), s.track);
                self.spawn(move || Msg::JamTrack {
                    seq,
                    by: None,
                    res: sc.track_by_id(id),
                });
            }
            return;
        }
        *fetching = None;
        if loading || settle.elapsed() < Duration::from_millis(700) {
            return;
        }
        let want = host_pos(s, *seen);
        if s.playing != playing {
            *settle = Instant::now();
            if s.playing {
                self.player.seek(Duration::from_millis(want));
                self.player.play();
            } else {
                self.player.pause();
            }
        } else if s.playing && pos.abs_diff(want) > DRIFT_MS {
            *settle = Instant::now();
            self.player.seek(Duration::from_millis(want));
        }
    }

    /// Kimliğinden okunan parça geldi
    pub(super) fn jam_track(&mut self, seq: u64, by: Option<String>, res: Result<Track, String>) {
        if seq != self.jam.seq || !self.jam.active() {
            return;
        }
        match (by, res) {
            (Some(by), Ok(t)) => {
                let title = t.title().to_owned();
                self.play_next_track(t);
                self.notify(
                    tf!("{} sıradakine ekledi: {}", "{} added up next: {}", by, title),
                    false,
                );
            }
            (None, Ok(t)) => {
                let want = match &self.jam.role {
                    Some(Role::Guest {
                        state: Some((s, _)), ..
                    }) => s.track,
                    _ => return,
                };
                if t.id == want {
                    self.queue = Arc::new(vec![t]);
                    self.unshuffled = None;
                    self.start(0);
                }
            }
            (_, Err(e)) => self.notify(tf!("Parça açılamadı: {}", "Couldn't open the track: {}", e), true),
        }
    }

    pub(super) fn jam_window(&mut self, ctx: &egui::Context) {
        if !self.jam.open {
            return;
        }
        let p = theme::p();
        let mut open = true;
        let (mut start, mut join, mut leave) = (false, false, false);
        let mut copy = None;
        let mut add_changed = false;
        egui::Window::new(t!("Birlikte dinle", "Listen together"))
            .id(egui::Id::new("jam"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -30.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(430.0);
                match &mut self.jam.role {
                    None => {
                        ui.label(
                            RichText::new(t!(
                                "Sen ne çalıyorsan arkadaşların da aynı anda duyar. Ses gönderilmez; herkes parçayı SoundCloud'dan kendisi çalar. Aynı Wi-Fi'de ya da Radmin/Tailscale/Hamachi gibi bir VPN'de olmanız yeterli.",
                                "Friends hear what you're playing, at the same moment. No audio is sent; everyone plays the track from SoundCloud. You just need to be on the same Wi-Fi, or on a VPN like Radmin, Tailscale or Hamachi."
                            ))
                            .size(13.0)
                            .color(p.secondary),
                        );
                        ui.add_space(12.0);
                        widgets::hrow(ui, 34.0, |ui| {
                            ui.label(RichText::new(t!("Adın", "Your name")).color(p.text));
                            let hint = self.jam_name();
                            let e = ui.add(
                                egui::TextEdit::singleline(&mut self.settings.jam_name)
                                    .hint_text(hint)
                                    .margin(vec2(10.0, 7.0))
                                    .desired_width(200.0),
                            );
                            add_changed |= e.lost_focus();
                        });
                        ui.add_space(12.0);
                        start = widgets::accent_button(ui, t!("Oda aç", "Start a room")).clicked();
                        ui.add_space(14.0);
                        ui.separator();
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("Ya da bir odaya katıl", "Or join a room")).color(p.text));
                        ui.add_space(6.0);
                        widgets::hrow(ui, 34.0, |ui| {
                            let e = ui.add(
                                egui::TextEdit::singleline(&mut self.jam.code_in)
                                    .hint_text("XXXXX-XXXXX-XXXXX")
                                    .margin(vec2(10.0, 7.0))
                                    .desired_width(230.0),
                            );
                            let enter = e.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            join = widgets::pill(ui, t!("Katıl", "Join"), true).clicked() || enter;
                        });
                    }
                    Some(Role::Host { codes, shown, .. }) => {
                        ui.label(
                            RichText::new(t!("Bu kodu arkadaşlarına gönder:", "Send this code to your friends:"))
                                .color(p.secondary),
                        );
                        ui.add_space(6.0);
                        if codes.len() > 1 {
                            widgets::hrow(ui, 32.0, |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for (i, (net, _)) in codes.iter().enumerate() {
                                    let name = if net.is_empty() { t!("Aynı Wi-Fi", "Same Wi-Fi") } else { net };
                                    if widgets::chip(ui, name, *shown == i).clicked() {
                                        *shown = i;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                        }
                        let code = codes.get(*shown).map_or("", |c| c.1.as_str());
                        let (r, resp) = ui.allocate_exact_size(vec2(430.0, 58.0), Sense::click());
                        ui.painter()
                            .rect_filled(r, 12.0, if resp.hovered() { p.surface_hi } else { p.surface });
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            code,
                            theme::bold(26.0),
                            p.accent,
                        );
                        if resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(t!("Tıkla: kopyala", "Click to copy"))
                            .clicked()
                        {
                            copy = Some(code.to_owned());
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(t!(
                                "Windows ilk seferde ağ izni sorarsa izin ver. Arkadaşın başka bir yerdeyse ikiniz de aynı VPN'e bağlanın, odayı VPN açıkken aç.",
                                "If Windows asks for network permission the first time, allow it. If your friend is elsewhere, both join the same VPN and start the room while it's on."
                            ))
                            .size(12.0)
                            .color(p.secondary),
                        );
                        ui.add_space(8.0);
                        widgets::hrow(ui, 28.0, |ui| {
                            add_changed |=
                                widgets::toggle(ui, &mut self.settings.jam_guests_add).changed();
                            ui.label(
                                RichText::new(t!("Konuklar sıraya parça ekleyebilsin", "Guests can add tracks"))
                                    .color(p.text),
                            );
                        });
                    }
                    Some(Role::Guest { name, .. }) => {
                        let text = match name {
                            Some(n) => tf!("{} çalıyor, sen de aynı anda dinliyorsun", "{} is playing; you hear it at the same moment", n),
                            None => t!("Bağlanılıyor…", "Connecting…").to_owned(),
                        };
                        ui.label(RichText::new(text).size(15.0).color(p.text));
                        ui.label(
                            RichText::new(t!(
                                "Bir parçaya sağ tıklayıp “Sıraya ekle” dersen ev sahibine önerilir.",
                                "Right-click a track and choose “Add to queue” to suggest it to the host."
                            ))
                            .size(12.0)
                            .color(p.secondary),
                        );
                    }
                }
                if self.jam.active() {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(tf!("Dinleyenler: {}", "Listening: {}", self.jam.people.len()))
                            .size(12.0)
                            .color(p.secondary),
                    );
                    for (i, n) in self.jam.people.iter().enumerate() {
                        let (r, _) = ui.allocate_exact_size(vec2(430.0, 28.0), Sense::hover());
                        let c = r.left_center() + vec2(14.0, 0.0);
                        ui.painter()
                            .circle_filled(c, 10.0, if i == 0 { p.accent } else { p.surface_hi });
                        icons::paint(
                            ui.painter(),
                            Icon::Person,
                            Rect::from_center_size(c, vec2(10.0, 10.0)),
                            if i == 0 { p.on_accent } else { p.text },
                        );
                        ui.painter().text(
                            r.left_center() + vec2(34.0, 0.0),
                            Align2::LEFT_CENTER,
                            n,
                            theme::regular(14.0),
                            p.text,
                        );
                    }
                    ui.add_space(10.0);
                    leave = widgets::pill(
                        ui,
                        if self.jam.is_guest() {
                            t!("Ayrıl", "Leave")
                        } else {
                            t!("Odayı kapat", "Close the room")
                        },
                        false,
                    )
                    .clicked();
                }
                if let Some(e) = &self.jam.err {
                    ui.add_space(8.0);
                    ui.label(RichText::new(e).size(13.0).color(egui::Color32::from_rgb(240, 120, 100)));
                }
            });
        if add_changed {
            if let Some(Role::Host { host, .. }) = &self.jam.role {
                host.set_allow_add(self.settings.jam_guests_add);
            }
            self.save_settings();
        }
        if start || join {
            self.jam.seq += 1;
            if start {
                self.jam_host();
            } else {
                self.jam_join();
            }
        }
        if leave {
            self.jam.err = None;
            self.jam_leave();
        }
        if let Some(c) = copy {
            self.copy(c);
        }
        self.jam.open = open;
    }
}
