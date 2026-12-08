//! Rust, app/settings_page.rs, Ayarlar sayfası (aranabilir bölümler/satırlar), giriş ve kısayollar pencereleri

use super::widgets;
use super::App;
use crate::discord::Discord;
use crate::eq::{BAND_LABELS, MAX_DB, PRESETS};
use crate::i18n::{self, LangPref};
use crate::settings::{Autostart, BarViz, ThemePref};
use crate::theme::{self, ACCENTS};
use eframe::egui::{self, vec2, Align, Color32, Frame, Layout, Margin, RichText, Sense, Stroke};

/// Bir satır: başlık, açıklama (arama için) ve sağdaki kontrol
fn row(ui: &mut egui::Ui, filter: &str, title: &str, desc: &str, control: impl FnOnce(&mut egui::Ui)) {
    if !matches(filter, &[title, desc]) {
        return;
    }
    let p = theme::p();
    ui.horizontal(|ui| {
        ui.set_min_height(44.0);
        let w = (ui.available_width() - 280.0).max(200.0);
        ui.allocate_ui_with_layout(vec2(w, 44.0), Layout::top_down(Align::Min), |ui| {
            ui.label(RichText::new(title).size(15.0).color(p.text));
            if !desc.is_empty() {
                ui.label(RichText::new(desc).size(13.0).color(p.secondary));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
    ui.add_space(10.0);
}

fn matches(filter: &str, texts: &[&str]) -> bool {
    filter.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(filter))
}

/// Bölüm kartı; içinde görünür satır yoksa çizilmez
fn section(
    ui: &mut egui::Ui,
    filter: &str,
    title: &str,
    rows: &[(&str, &str)],
    body: impl FnOnce(&mut egui::Ui),
) {
    let any = matches(filter, &[title]) || rows.iter().any(|(t, d)| matches(filter, &[t, d]));
    if !any {
        return;
    }
    let p = theme::p();
    ui.add_space(10.0);
    ui.label(RichText::new(title).font(theme::bold(18.0)).color(p.text));
    ui.add_space(8.0);
    Frame::none()
        .fill(if p.dark {
            theme::mix(p.bg, p.surface, 0.45)
        } else {
            p.card
        })
        .stroke(Stroke::new(1.0_f32, p.outline))
        .rounding(10.0)
        .inner_margin(Margin {
            left: 20.0,
            right: 20.0,
            top: 16.0,
            bottom: 6.0,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(820.0));
            body(ui);
        });
    ui.add_space(8.0);
}

fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let p = theme::p();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = theme::mix(p.faint, p.accent, t);
    ui.painter().rect_filled(rect, 12.0, bg);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 9.0, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl App {
    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let p = theme::p();
        let mut changed = false;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("settings")
            .auto_shrink(false);
        if std::mem::take(&mut self.scroll_reset) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show(ui, |ui| {
            ui.set_max_width(860.0);
            ui.add_space(12.0);
            ui.label(RichText::new(t!("Ayarlar", "Settings")).font(theme::bold(30.0)).color(p.text));
            ui.add_space(10.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.settings_filter)
                    .hint_text(t!("Ayarlarda ara", "Search settings"))
                    .desired_width(400.0)
                    .margin(vec2(12.0, 8.0)),
            );
            let f = self.settings_filter.trim().to_lowercase();
            let f = f.as_str();

            // ---- Hesap
            section(ui, f, t!("Hesap", "Account"), &[(t!("Oturum", "Session"), "")], |ui| {
                if let Some(me) = self.me.clone() {
                    ui.horizontal(|ui| {
                        let url = me.avatar_url.as_ref().map(|u| u.replacen("-large.", "-t67x67.", 1));
                        let tex = url.as_deref().and_then(|u| self.art_tex(u));
                        let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                        widgets::art(ui, r, tex, me.id, 0.0, true);
                        ui.vertical(|ui| {
                            ui.add_space(6.0);
                            ui.label(RichText::new(&me.username).font(theme::bold(16.0)).color(p.text));
                            ui.label(RichText::new(tf!("{} olarak bağlandı", "Connected as {}", me.username)).size(12.0).color(p.secondary));
                            ui.label(
                                RichText::new(tf!(
                                    "{} takipçi · {} takip",
                                    "{} followers · {} following",
                                    crate::util::fmt_count(me.followers_count.unwrap_or(0)),
                                    crate::util::fmt_count(me.followings_count.unwrap_or(0))
                                ))
                                .size(12.0)
                                .color(p.secondary),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::pill(ui, t!("Oturumu kapat", "Sign out"), false).clicked() {
                                self.logout();
                            }
                        });
                    });
                    ui.add_space(10.0);
                } else {
                    row(ui, "", t!("Giriş yapılmadı", "Not signed in"), t!("Beğenilerin, playlist'lerin ve akışın için giriş yap.", "Sign in for your likes, playlists and feed."), |ui| {
                        if widgets::pill(ui, t!("Giriş yap", "Sign in"), true).clicked() {
                            self.login_open = true;
                        }
                    });
                }
                row(ui, f, t!("Oturum", "Session"), t!("Anahtar yalnızca bu bilgisayarda saklanır.", "The token is stored only on this computer."), |ui| {
                    if widgets::pill(ui, t!("Klasörü aç", "Open folder"), false).clicked() {
                        if let Some(dir) = crate::session::config_dir() {
                            let _ = std::fs::create_dir_all(&dir);
                            self.ctx.open_url(egui::OpenUrl::new_tab(format!("file://{}", dir.display())));
                        }
                    }
                });
            });

            // ---- Oynatma
            section(
                ui,
                f,
                t!("Oynatma", "Playback"),
                &[
                    (t!("Otomatik oynatma", "Autoplay"), ""),
                    (t!("Kaldığın yerden devam et", "Resume where you left off"), ""),
                    (t!("Geçişli çalma", "Crossfade"), "gapless"),
                    (t!("Çalma hızı", "Playback speed"), "nightcore slowed"),
                    (t!("Önbellek", "Cache"), "offline"),
                    (t!("Uyku zamanlayıcısı", "Sleep timer"), ""),
                ],
                |ui| {
                    row(ui, f, t!("Otomatik oynatma", "Autoplay"), t!("Liste bitince benzer parçaları çalmaya devam et.", "Keep playing similar tracks when your music ends."), |ui| {
                        changed |= toggle(ui, &mut self.settings.autoplay).changed();
                    });
                    row(ui, f, t!("Kaldığın yerden devam et", "Resume where you left off"), t!("Açılışta son sırayı ve parçayı geri getir; oynata basınca kaldığı saniyeden sürer.", "Bring back your last queue and track on start; press play to continue from the same second."), |ui| {
                        if toggle(ui, &mut self.settings.resume).changed() {
                            changed = true;
                            if !self.settings.resume {
                                crate::local::save_resume(&crate::local::Resume::default());
                            }
                        }
                    });
                    row(ui, f, t!("Geçişli çalma", "Crossfade"), t!("Parça biterken sıradaki üst üste binerek başlasın. 0 = geçiş yok, yine de boşluksuz çalar (sıradaki önceden indirilir).", "Overlap the end of a track with the next one. 0 = no overlap, still gapless (the next track is fetched early)."), |ui| {
                        let s = ui.add(egui::Slider::new(&mut self.settings.crossfade, 0..=12).suffix(t!(" sn", " s")));
                        changed |= s.drag_stopped() || (s.changed() && !s.dragged());
                    });
                    row(ui, f, t!("Çalma hızı", "Playback speed"), t!("Hızlandırınca ses incelir (nightcore), yavaşlatınca kalınlaşır (slowed). Alt çubuktaki hız düğmesinden de değişir.", "Faster raises the pitch (nightcore), slower lowers it (slowed). Also on the player bar."), |ui| {
                        if self.settings.speed != 1.0 && ui.button(t!("Sıfırla", "Reset")).clicked() {
                            self.set_speed(1.0);
                        }
                        let mut v = self.settings.speed;
                        let s = ui.add(egui::Slider::new(&mut v, 0.5..=2.0).step_by(0.05).suffix("x"));
                        if s.changed() {
                            self.set_speed(v);
                        }
                    });
                    row(ui, f, t!("Önbellek", "Cache"), t!("Son çalınan parçalar diskte tutulur; tekrar çalınca indirmeden anında başlar. 0 = kapalı.", "Recently played tracks are kept on disk and start instantly next time. 0 = off."), |ui| {
                        if widgets::pill(ui, t!("Temizle", "Clear"), false).clicked() {
                            crate::cache::clear();
                            self.cache_usage = None;
                            self.notify(t!("Önbellek temizlendi", "Cache cleared"), false);
                        }
                        let (n, bytes) = *self.cache_usage.get_or_insert_with(crate::cache::usage);
                        ui.label(RichText::new(tf!("{} parça · {} MB", "{} tracks · {} MB", n, bytes / (1024 * 1024))).size(12.0).color(theme::p().secondary));
                        let s = ui.add(egui::Slider::new(&mut self.settings.cache_tracks, 0..=100).suffix(t!(" parça", " tracks")));
                        if s.drag_stopped() || (s.changed() && !s.dragged()) {
                            changed = true;
                            crate::cache::prune(self.settings.cache_tracks as usize);
                            self.cache_usage = None;
                        }
                    });
                    row(ui, f, t!("Uyku zamanlayıcısı", "Sleep timer"), t!("Belirli bir süre sonra ya da parça bitince durdur.", "Stop after a while or when the track ends."), |ui| {
                        self.sleep_button(ui);
                    });
                },
            );

            // ---- Uygulama
            section(
                ui,
                f,
                t!("Uygulama", "Application"),
                &[
                    (t!("Pencere kapanınca çalmaya devam et", "Keep music playing when the window closes"), ""),
                    (t!("Bilgisayarla başlat", "Start with your computer"), ""),
                    (t!("Medya tuşları", "Media keys"), ""),
                    ("Discord", ""),
                ],
                |ui| {
                    if self.desktop.has_tray() {
                        row(ui, f, t!("Pencere kapanınca çalmaya devam et", "Keep music playing when the window closes"), t!("Kapat düğmesi RustCloud'u tepsiye gizler.", "The close button hides RustCloud in the tray."), |ui| {
                            changed |= toggle(ui, &mut self.settings.keep_playing_on_close).changed();
                        });
                    }
                    row(ui, f, t!("Bilgisayarla başlat", "Start with your computer"), t!("Oturum açınca RustCloud kendiliğinden açılsın.", "Open RustCloud when you sign in to your computer."), |ui| {
                        let before = self.settings.autostart;
                        egui::ComboBox::from_id_salt("autostart")
                            .selected_text(autostart_label(self.settings.autostart))
                            .show_ui(ui, |ui| {
                                for m in [Autostart::Off, Autostart::Window, Autostart::Tray] {
                                    ui.selectable_value(&mut self.settings.autostart, m, autostart_label(m));
                                }
                            });
                        if self.settings.autostart != before {
                            changed = true;
                            if let Err(e) = crate::desktop::set_autostart(self.settings.autostart) {
                                self.notify(tf!("Başlangıç ayarlanamadı: {}", "Couldn't set startup: {}", e), true);
                            }
                        }
                    });
                    row(ui, f, t!("Medya tuşları", "Media keys"), t!("Klavyedeki oynat/sonraki tuşları ve sistemin medya penceresi. Değişiklik yeniden başlatınca uygulanır.", "Keyboard play/next keys and the system media overlay. Applies after a restart."), |ui| {
                        changed |= toggle(ui, &mut self.settings.media_keys).changed();
                    });
                    row(ui, f, "Discord", t!("Dinlediğin parçayı Discord profilinde göster.", "Show what you're listening to on your Discord profile."), |ui| {
                        if Discord::available() && toggle(ui, &mut self.settings.discord).changed() {
                            changed = true;
                            if !self.settings.discord {
                                self.discord.set(None);
                                self.discord_key = None;
                            }
                        }
                    });
                },
            );

            // ---- Görünüm
            let mut theme_changed = false;
            section(
                ui,
                f,
                t!("Görünüm", "Appearance"),
                &[
                    (t!("Tema", "Theme"), ""),
                    (t!("Vurgu rengi", "Accent colour"), ""),
                    (t!("Kapak rengini kullan", "Colour from album art"), ""),
                    (t!("Kompakt parça listesi", "Compact track list"), ""),
                    (t!("Kenar çubuğunda büyük kapak", "Large cover in the sidebar"), ""),
                    (t!("Oynatıcı çubuğu görselleştiricisi", "Player bar visualizer"), ""),
                    (t!("Dil", "Language"), ""),
                ],
                |ui| {
                    row(ui, f, t!("Tema", "Theme"), t!("Açık, koyu ya da sistem görünümü.", "Light, dark or follow the system."), |ui| {
                        egui::ComboBox::from_id_salt("theme").selected_text(theme_label(self.settings.theme)).show_ui(ui, |ui| {
                            for t in [ThemePref::System, ThemePref::Dark, ThemePref::Light] {
                                if ui.selectable_value(&mut self.settings.theme, t, theme_label(t)).changed() {
                                    theme_changed = true;
                                }
                            }
                        });
                    });
                    row(ui, f, t!("Vurgu rengi", "Accent colour"), t!("Düğmelerin ve vurguların rengi.", "Colour of buttons and highlights."), |ui| {
                        for (tr, en, c) in ACCENTS.iter().rev() {
                            let sel = self.settings.accent == theme::rgb_u32(*c);
                            let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                            ui.painter().circle_filled(r.center(), 11.0, *c);
                            if sel {
                                ui.painter().circle_stroke(r.center(), 12.5, Stroke::new(2.0_f32, p.text));
                            }
                            if resp.on_hover_text(if i18n::en() { *en } else { *tr }).clicked() {
                                self.settings.accent = theme::rgb_u32(*c);
                                theme_changed = true;
                            }
                        }
                    });
                    row(ui, f, t!("Kapak rengini kullan", "Colour from album art"), t!("Sayfa başlıkları kapağın rengini alsın.", "Page headers take the colour of the artwork."), |ui| {
                        changed |= toggle(ui, &mut self.settings.art_color).changed();
                    });
                    row(ui, f, t!("Kompakt parça listesi", "Compact track list"), t!("Her parçayı kapaksız, tek satırda göster.", "Show each track on one line without a cover."), |ui| {
                        changed |= toggle(ui, &mut self.settings.compact).changed();
                    });
                    row(ui, f, t!("Kenar çubuğunda büyük kapak", "Large cover in the sidebar"), t!("Çalan parçanın kapağı kitaplığın altında görünsün.", "Show the playing track's cover under your library."), |ui| {
                        changed |= toggle(ui, &mut self.settings.sidebar_art).changed();
                    });
                    row(ui, f, t!("Oynatıcı çubuğu görselleştiricisi", "Player bar visualizer"), t!("Alt çubukta küçük spektrum ya da dalga.", "A small spectrum or waveform in the player bar."), |ui| {
                        egui::ComboBox::from_id_salt("barviz").selected_text(viz_label(self.settings.bar_viz)).show_ui(ui, |ui| {
                            for v in [BarViz::Off, BarViz::Spectrum, BarViz::Wave] {
                                changed |= ui.selectable_value(&mut self.settings.bar_viz, v, viz_label(v)).changed();
                            }
                        });
                    });
                    row(ui, f, t!("Dil", "Language"), t!("Arayüz dili.", "Interface language."), |ui| {
                        egui::ComboBox::from_id_salt("lang").selected_text(lang_label(self.settings.lang)).show_ui(ui, |ui| {
                            for l in [LangPref::System, LangPref::Turkish, LangPref::English] {
                                if ui.selectable_value(&mut self.settings.lang, l, lang_label(l)).changed() {
                                    i18n::apply(l);
                                    changed = true;
                                }
                            }
                        });
                    });
                },
            );
            if theme_changed {
                changed = true;
                self.apply_theme();
            }

            // ---- Mini oynatıcı
            section(ui, f, t!("Mini oynatıcı", "Mini player"), &[(t!("Her zaman üstte", "Always on top"), "")], |ui| {
                row(ui, f, t!("Her zaman üstte", "Always on top"), t!("Mini oynatıcı diğer pencerelerin üstünde dursun.", "Keep the mini player above everything else."), |ui| {
                    changed |= toggle(ui, &mut self.settings.mini_on_top).changed();
                });
                row(ui, f, t!("Mini oynatıcıyı göster", "Show the mini player"), "Ctrl+M", |ui| {
                    if widgets::pill(ui, t!("Aç", "Open"), false).clicked() {
                        self.set_mini(true);
                    }
                });
            });

            // ---- Efektler
            section(
                ui,
                f,
                t!("Efektler", "Effects"),
                &[
                    (t!("Hazır efektler", "Effect presets"), "slowed reverb nightcore 8d"),
                    (t!("Tonu koru", "Keep pitch"), "tempo"),
                    (t!("Yankı", "Reverb"), "reverb"),
                    (t!("8D ses", "8D audio"), "8d"),
                ],
                |ui| {
                    row(ui, f, t!("Hazır efektler", "Effect presets"), t!("Tek tıkla: normal, slowed + reverb, nightcore, 8D.", "One click: normal, slowed + reverb, nightcore, 8D."), |ui| {
                        let now = self.fx_preset_now();
                        for (k, name) in [(3u8, "8D"), (2, "Nightcore"), (1, "Slowed + reverb"), (0, t!("Normal", "Normal"))] {
                            if widgets::pill(ui, name, now == Some(k)).clicked() {
                                self.fx_preset(k);
                            }
                        }
                    });
                    row(ui, f, t!("Tonu koru", "Keep pitch"), t!("Açıkken hız yalnızca temposu değiştirir, ses incelip kalınlaşmaz. Kapalıyken plak gibi (nightcore/slowed).", "On: speed changes only the tempo, the pitch stays. Off: like a record (nightcore/slowed)."), |ui| {
                        if toggle(ui, &mut self.settings.keep_pitch).changed() {
                            self.apply_fx();
                            changed = true;
                        }
                    });
                    row(ui, f, t!("Yankı", "Reverb"), t!("Büyük bir odada çalıyormuş gibi. 0 = kapalı.", "Like playing in a big room. 0 = off."), |ui| {
                        let mut room = self.settings.room;
                        let r = ui.add(egui::Slider::new(&mut room, 0.0..=1.0).show_value(false).text(t!("oda", "room")));
                        let mut mix = self.settings.reverb;
                        let m = ui.add(egui::Slider::new(&mut mix, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                        if r.changed() || m.changed() {
                            self.settings.reverb = mix;
                            self.settings.room = room;
                            self.apply_fx();
                        }
                        changed |= r.drag_stopped() || m.drag_stopped() || ((r.changed() || m.changed()) && !r.dragged() && !m.dragged());
                    });
                    row(ui, f, t!("8D ses", "8D audio"), t!("Ses kafanın etrafında döner; kulaklıkla dinle. Sağdaki ayar dönme hızı.", "The sound circles around your head; use headphones. The slider sets the speed."), |ui| {
                        let mut rate = self.settings.pan8d_rate;
                        let r = ui.add_enabled(
                            self.settings.pan8d,
                            egui::Slider::new(&mut rate, 0.03..=0.5).custom_formatter(|v, _| tf!("{:.0} sn/tur", "{:.0} s/turn", 1.0 / v)),
                        );
                        if r.changed() {
                            self.settings.pan8d_rate = rate;
                            self.apply_fx();
                        }
                        changed |= r.drag_stopped();
                        if toggle(ui, &mut self.settings.pan8d).changed() {
                            self.apply_fx();
                            changed = true;
                        }
                    });
                },
            );

            // ---- Ekolayzer
            let mut eq_changed = false;
            section(ui, f, t!("Ekolayzer", "Equalizer"), &[(t!("Ekolayzer", "Equalizer"), ""), (t!("Ön kazanç", "Preamp"), ""), (t!("Hazır ayar", "Preset"), "")], |ui| {
                row(ui, f, t!("Ekolayzer", "Equalizer"), t!("10 bantlı ses ayarı.", "10-band tone control."), |ui| {
                    eq_changed |= toggle(ui, &mut self.settings.eq.enabled).changed();
                });
                row(ui, f, t!("Hazır ayar", "Preset"), "", |ui| {
                    let name = |i: usize| if i18n::en() { PRESETS[i].1 } else { PRESETS[i].0 };
                    let cur = self.settings.eq_preset.min(PRESETS.len() - 1);
                    egui::ComboBox::from_id_salt("eq_preset").selected_text(name(cur)).show_ui(ui, |ui| {
                        for i in 0..PRESETS.len() {
                            if ui.selectable_label(i == cur, name(i)).clicked() {
                                self.settings.eq_preset = i;
                                self.settings.eq.gains_db = PRESETS[i].2;
                                eq_changed = true;
                            }
                        }
                    });
                });
                row(ui, f, t!("Ön kazanç", "Preamp"), t!("Ekolayzer öncesi ses seviyesi.", "Level before the equalizer."), |ui| {
                    eq_changed |= ui
                        .add(egui::Slider::new(&mut self.settings.eq.preamp_db, -MAX_DB..=MAX_DB).suffix(" dB").fixed_decimals(1))
                        .changed();
                });
                if matches(f, &[t!("Ekolayzer", "Equalizer"), t!("Bantlar", "Bands")]) {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        ui.spacing_mut().slider_width = 120.0;
                        for (i, label) in BAND_LABELS.iter().enumerate() {
                            ui.vertical(|ui| {
                                ui.set_width(30.0);
                                let s = egui::Slider::new(&mut self.settings.eq.gains_db[i], -MAX_DB..=MAX_DB).vertical().show_value(false);
                                if ui.add(s).on_hover_text(format!("{:+.1} dB", self.settings.eq.gains_db[i])).changed() {
                                    eq_changed = true;
                                }
                                ui.label(RichText::new(*label).size(11.0).color(p.secondary));
                            });
                        }
                    });
                    ui.add_space(12.0);
                }
            });
            if eq_changed {
                self.eq.set(self.settings.eq);
                changed = true;
            }

            // ---- Depolama
            section(ui, f, t!("Depolama", "Storage"), &[(t!("Kapak önbelleği", "Artwork cache"), "")], |ui| {
                let n = self.art_count();
                row(ui, f, t!("Kapak önbelleği", "Artwork cache"), &tf!("Bellekte {} kapak", "{} covers in memory", n), |ui| {
                    if widgets::pill(ui, t!("Temizle", "Clear"), false).clicked() {
                        self.clear_art();
                    }
                });
            });

            // ---- Last.fm
            section(
                ui,
                f,
                "Last.fm",
                &[(t!("Last.fm'e işle", "Scrobble to Last.fm"), "scrobble"), (t!("API anahtarı", "API key"), "")],
                |ui| {
                    if !self.settings.lastfm_session.is_empty() {
                        let user = self.settings.lastfm_user.clone();
                        row(ui, f, &tf!("Bağlı: {}", "Connected: {}", user), t!("Yarısı ya da 4 dakikası dinlenen parçalar profiline işlenir.", "Tracks you play past half (or 4 minutes) are scrobbled."), |ui| {
                            if widgets::pill(ui, t!("Bağlantıyı kes", "Disconnect"), false).clicked() {
                                self.lastfm_disconnect();
                            }
                            if widgets::pill(ui, t!("Profili aç", "Open profile"), false).clicked() {
                                self.ctx.open_url(egui::OpenUrl::new_tab(format!("https://www.last.fm/user/{user}")));
                            }
                            changed |= toggle(ui, &mut self.settings.lastfm_on).changed();
                        });
                    } else {
                        row(ui, f, t!("API anahtarı", "API key"), t!("last.fm/api/account/create sayfasından ücretsiz bir API hesabı aç, iki anahtarı buraya yapıştır. Anahtarlar yalnızca bu bilgisayarda saklanır.", "Create a free API account at last.fm/api/account/create and paste both keys here. They're stored only on this computer."), |ui| {
                            if widgets::pill(ui, t!("Anahtar al", "Get keys"), false).clicked() {
                                self.ctx.open_url(egui::OpenUrl::new_tab("https://www.last.fm/api/account/create"));
                            }
                            ui.add(egui::TextEdit::singleline(&mut self.settings.lastfm_secret).password(true).hint_text(t!("Gizli anahtar", "Shared secret")).desired_width(150.0));
                            ui.add(egui::TextEdit::singleline(&mut self.settings.lastfm_key).hint_text(t!("API anahtarı", "API key")).desired_width(150.0));
                        });
                        row(ui, f, t!("Last.fm'e işle", "Scrobble to Last.fm"), t!("Bağlan'a bas, tarayıcıda izin ver, sonra Onayladım'a bas.", "Press Connect, allow it in the browser, then press I've allowed it."), |ui| {
                            if self.lastfm_busy {
                                ui.spinner();
                            } else if self.lastfm_token.is_some() {
                                if widgets::pill(ui, t!("Onayladım", "I've allowed it"), true).clicked() {
                                    self.lastfm_finish();
                                }
                            } else if widgets::pill(ui, t!("Bağlan", "Connect"), true).clicked() {
                                self.lastfm_connect();
                            }
                        });
                    }
                },
            );

            // ---- Güncellemeler
            section(ui, f, t!("Güncellemeler", "Updates"), &[(t!("Otomatik güncelleme denetimi", "Automatic update checks"), "")], |ui| {
                row(ui, f, t!("Otomatik güncelleme denetimi", "Automatic update checks"), t!("Açılışta yeni sürüm var mı bak.", "Look for a new version at startup."), |ui| {
                    changed |= toggle(ui, &mut self.settings.auto_update).changed();
                });
                let status = match &self.update {
                    Some(_) => self.update_label().unwrap_or_default(),
                    None if self.update_checking => t!("Denetleniyor…", "Checking…").to_owned(),
                    None => tf!("RustCloud {}", "RustCloud {}", env!("APP_VERSION")),
                };
                row(ui, f, t!("Güncellemeleri denetle", "Check for updates"), &status, |ui| {
                    if self.update.is_some() {
                        let label = if self.update_ready.is_some() {
                            t!("Yeniden başlat", "Restart")
                        } else {
                            t!("Güncelle", "Update")
                        };
                        if self.update_progress.is_none() && widgets::pill(ui, label, true).clicked() {
                            self.start_update();
                        }
                    }
                    if widgets::pill(ui, t!("Şimdi denetle", "Check now"), false).clicked() {
                        self.check_update();
                    }
                });
            });

            // ---- Hakkında
            section(ui, f, t!("Hakkında", "About"), &[("RustCloud", "")], |ui| {
                row(ui, f, &format!("RustCloud {}", env!("APP_VERSION")), t!("Resmi olmayan, hafif SoundCloud istemcisi. SoundCloud ile bağlantılı değildir.", "An unofficial, lightweight SoundCloud client. Not affiliated with SoundCloud."), |ui| {
                    if widgets::pill(ui, t!("Kaynak kodu", "Source code"), false).clicked() {
                        self.ctx.open_url(egui::OpenUrl::new_tab("https://github.com/pirtik-sketch/RustCloud"));
                    }
                    if widgets::pill(ui, t!("Sürüm notları", "Release notes"), false).clicked() {
                        self.ctx.open_url(egui::OpenUrl::new_tab("https://github.com/pirtik-sketch/RustCloud/releases"));
                    }
                    if widgets::pill(ui, t!("Klavye kısayolları", "Keyboard shortcuts"), false).clicked() {
                        self.shortcuts_open = true;
                    }
                });
            });

            if !f.is_empty() && !any_visible(f) {
                ui.add_space(30.0);
                ui.label(RichText::new(tf!("“{}” için ayar yok", "No settings for “{}”", self.settings_filter.trim())).font(theme::bold(18.0)).color(p.text));
                ui.label(RichText::new(t!("Daha az kelime dene ya da yazımı kontrol et.", "Try fewer words, or check the spelling.")).color(p.secondary));
            }
            ui.add_space(40.0);
        });
        if changed {
            self.save_settings();
        }
    }

    pub(super) fn login_window(&mut self, ctx: &egui::Context) {
        if !self.login_open {
            return;
        }
        let p = theme::p();
        let mut open = true;
        egui::Window::new(t!("SoundCloud hesabına giriş", "Sign in to SoundCloud"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(RichText::new(t!("Tarayıcındaki oturumu kullanarak giriş yaparsın:", "You sign in using the session from your browser:")).color(p.text));
                ui.add_space(6.0);
                const STEPS_TR: [&str; 5] = [
                    "1. Tarayıcıda soundcloud.com'a giriş yap.",
                    "2. F12 → Network (Ağ) sekmesi → filtreye api-v2 yaz → F5 ile yenile.",
                    "3. Bir satıra tıkla → Headers → Request Headers.",
                    "4. authorization değerini kopyala (OAuth 2-... ile başlar).",
                    "5. Aşağıya yapıştır.",
                ];
                const STEPS_EN: [&str; 5] = [
                    "1. Sign in to soundcloud.com in your browser.",
                    "2. F12 → Network tab → type api-v2 in the filter → reload with F5.",
                    "3. Click any request → Headers → Request Headers.",
                    "4. Copy the authorization value (starts with OAuth 2-...).",
                    "5. Paste it below.",
                ];
                for step in if i18n::en() { STEPS_EN } else { STEPS_TR } {
                    ui.label(RichText::new(step).size(13.0).color(p.secondary));
                }
                ui.add_space(8.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.login_input)
                        .password(true)
                        .hint_text("OAuth 2-xxxxxx-xxxxxxxxx-xxxxxxxxxxxx")
                        .desired_width(f32::INFINITY)
                        .margin(vec2(10.0, 8.0)),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if (widgets::pill(ui, t!("Giriş yap", "Sign in"), true).clicked() || enter) && !self.login_busy {
                        self.submit_login();
                    }
                    if self.login_busy {
                        ui.spinner();
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t!(
                        "Anahtar sadece bu bilgisayarda saklanır. Hesabına tam erişim verir, kimseyle paylaşma. Çıkış yapınca silinir.",
                        "The token is stored only on this computer. It grants full access to your account, so don't share it. Signing out deletes it."
                    ))
                    .size(12.0)
                    .color(p.secondary),
                );
            });
        if !open {
            self.login_open = false;
        }
    }

    pub(super) fn shortcuts_window(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_open {
            return;
        }
        let p = theme::p();
        let mut open = true;
        egui::Window::new(t!("Klavye kısayolları", "Keyboard shortcuts"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .show(ctx, |ui| {
                let rows: [(&str, &str, &str); 13] = [
                    ("Space", "Oynat / duraklat", "Play / pause"),
                    ("← / →", "10 sn geri / ileri", "Seek 10 s back / forward"),
                    ("Ctrl + ← / →", "Önceki / sonraki parça", "Previous / next track"),
                    ("Ctrl + ↑ / ↓", "Sesi aç / kıs", "Volume up / down"),
                    ("Ctrl + S", "Karıştır", "Shuffle"),
                    ("Ctrl + R", "Tekrar modu", "Repeat mode"),
                    ("Ctrl + M", "Mini oynatıcı", "Mini player"),
                    ("Ctrl + Q", "Sıra paneli", "Queue panel"),
                    ("Ctrl + L / F", "Aramaya git", "Focus search"),
                    ("Ctrl + ,", "Ayarlar", "Settings"),
                    ("Alt + ← / →", "Geri / ileri", "Back / forward"),
                    ("Çift tık", "Parçayı çal", "Play track"),
                    ("Sağ tık", "Parça menüsü", "Track menu"),
                ];
                egui::Grid::new("keys")
                    .num_columns(2)
                    .spacing(vec2(24.0, 8.0))
                    .show(ui, |ui| {
                        for (k, tr, en) in rows {
                            ui.label(RichText::new(k).font(theme::bold(13.0)).color(p.text));
                            ui.label(RichText::new(if i18n::en() { en } else { tr }).color(p.secondary));
                            ui.end_row();
                        }
                    });
            });
        if !open {
            self.shortcuts_open = false;
        }
    }
}

fn any_visible(f: &str) -> bool {
    // bölüm başlıkları ve satır metinlerinin kababa listesi: arama sonucu boş mesajı için
    let words = [
        "hesap",
        "account",
        "oturum",
        "session",
        "oynatma",
        "playback",
        "otomatik",
        "autoplay",
        "uyku",
        "sleep",
        "uygulama",
        "application",
        "pencere",
        "window",
        "tepsi",
        "tray",
        "başlat",
        "start",
        "medya",
        "media",
        "discord",
        "görünüm",
        "appearance",
        "tema",
        "theme",
        "vurgu",
        "accent",
        "kapak",
        "cover",
        "art",
        "kompakt",
        "compact",
        "görselleştirici",
        "visualizer",
        "dil",
        "language",
        "mini",
        "üstte",
        "top",
        "ekolayzer",
        "equalizer",
        "kazanç",
        "preamp",
        "hazır",
        "preset",
        "bant",
        "band",
        "depolama",
        "storage",
        "önbellek",
        "cache",
        "güncelleme",
        "update",
        "hakkında",
        "about",
        "kısayol",
        "shortcut",
        "kaynak",
        "source",
        "sürüm",
        "version",
        "rustcloud",
    ];
    words.iter().any(|w| w.contains(f) || f.contains(w))
}

fn theme_label(t: ThemePref) -> &'static str {
    match t {
        ThemePref::System => t!("Sistemi izle", "Follow system"),
        ThemePref::Dark => t!("Koyu", "Dark"),
        ThemePref::Light => t!("Açık", "Light"),
    }
}

fn viz_label(v: BarViz) -> &'static str {
    match v {
        BarViz::Off => t!("Kapalı", "Off"),
        BarViz::Spectrum => t!("Spektrum", "Spectrum"),
        BarViz::Wave => t!("Dalga", "Waveform"),
    }
}

fn lang_label(l: LangPref) -> &'static str {
    match l {
        LangPref::System => t!("Sistem dili", "System language"),
        LangPref::Turkish => "Türkçe",
        LangPref::English => "English",
    }
}

fn autostart_label(a: Autostart) -> &'static str {
    match a {
        Autostart::Off => t!("Kapalı", "Off"),
        Autostart::Window => t!("Pencereyle", "With the window"),
        Autostart::Tray => t!("Tepside", "In the tray"),
    }
}
