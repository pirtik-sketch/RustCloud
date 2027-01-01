//! Rust, app/suggest.rs, kendi listenin altındaki öneriler — listeden seçilen birkaç şarkının benzerleri harmanlanır;
//! "Ekle"ye basınca listeye girer, yerine sıradaki gelir

use super::pages::Act;
use super::quickadd::{drag_sense, DragSrc};
use super::quiz::same_name;
use super::widgets::{self, one_line};
use super::{App, Msg};
use crate::icons::{self, Icon};
use crate::sc::Track;
use crate::theme;
use crate::util::{fmt_time, next_rand};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense};
use std::collections::{HashMap, HashSet};

const ROW: f32 = 54.0;
const HEAD: f32 = 66.0;
/// Bir seferde gösterilen öneri ve benzerleri sorulan şarkı sayısı
const SHOWN: usize = 8;
const SEEDS: usize = 4;

#[derive(Default)]
pub(super) struct Suggestions {
    list: u64,
    /// "Yenile"ye her basışta artar: eski istek geç gelirse atılır
    round: u32,
    busy: bool,
    tried: bool,
    items: Vec<Track>,
}

/// Benzer listelerini harmanla: birden çok şarkıya benzeyen ve listelerde önde duran öne geçer
pub(super) fn blend(lists: Vec<Vec<Track>>, have: &HashSet<u64>, names: &HashSet<String>) -> Vec<Track> {
    let mut score: HashMap<u64, f32> = HashMap::new();
    let mut all: Vec<Track> = Vec::new();
    for list in lists {
        for (i, t) in list.into_iter().enumerate() {
            let s = score.entry(t.id).or_insert(0.0);
            if *s == 0.0 {
                all.push(t.clone());
            }
            *s += 1.0 / (i as f32 + 4.0);
        }
    }
    // aynı şarkının başka yüklemesi bir kez, listede olan hiç önerilmez
    let mut seen = names.clone();
    all.retain(|t| !have.contains(&t.id) && t.is_playable() && !t.is_preview() && seen.insert(same_name(t)));
    all.sort_by(|a, b| score[&b.id].total_cmp(&score[&a.id]));
    all
}

impl App {
    /// Listenin altında önerilere ayrılacak yer
    pub(super) fn suggestions_height(&self) -> f32 {
        let s = &self.suggestions;
        let Some(id) = self.page.local.filter(|_| self.page.filter.is_empty()) else {
            return 0.0;
        };
        if self.page.tracks.is_empty() || self.is_ruled(id) || self.tidy.copies.is_some() {
            return 0.0;
        }
        let rows = if s.list == id { s.items.len().min(SHOWN) } else { 0 };
        HEAD + rows.max(1) as f32 * ROW + 24.0
    }

    /// Gösterilenlerin yerine sıradakiler; bitince başka şarkılardan yeniden istenir
    fn more_suggestions(&mut self, id: u64) {
        let s = &mut self.suggestions;
        if s.items.len() > SHOWN {
            s.items.drain(..SHOWN);
        } else {
            self.fetch_suggestions(id);
        }
    }

    fn fetch_suggestions(&mut self, id: u64) {
        let Some(l) = self.locals.iter().find(|l| l.id == id) else {
            return;
        };
        let n = l.tracks.len();
        if n == 0 {
            return;
        }
        // son eklenen iki şarkı ve listeden rastgele birkaç tane
        let mut seeds: Vec<u64> = Vec::new();
        if self.suggestions.list != id {
            seeds.extend(l.tracks.iter().rev().take(2).map(|t| t.id));
        }
        for _ in 0..24 {
            let t = &l.tracks[(next_rand(&mut self.rng) % n as u64) as usize];
            if seeds.len() < SEEDS && !seeds.contains(&t.id) {
                seeds.push(t.id);
            }
        }
        let s = &mut self.suggestions;
        if s.list != id {
            *s = Suggestions {
                list: id,
                ..Suggestions::default()
            };
        }
        s.round += 1;
        s.busy = true;
        s.tried = true;
        let (sc, round) = (self.sc.clone(), s.round);
        self.spawn(move || {
            let lists = std::thread::scope(|x| {
                let jobs: Vec<_> = seeds.iter().map(|id| x.spawn(|| sc.related(*id))).collect();
                jobs.into_iter()
                    .filter_map(|j| j.join().ok()?.ok())
                    .collect::<Vec<_>>()
            });
            Msg::Suggestions {
                list: id,
                round,
                lists,
            }
        });
    }

    pub(super) fn suggestions_ready(&mut self, list: u64, round: u32, lists: Vec<Vec<Track>>) {
        if (self.suggestions.list, self.suggestions.round) != (list, round) {
            return;
        }
        let Some(l) = self.locals.iter().find(|l| l.id == list) else {
            return;
        };
        let have = l.tracks.iter().map(|t| t.id).collect();
        let names = l.tracks.iter().map(same_name).collect();
        let items = self.wanted(blend(lists, &have, &names));
        let s = &mut self.suggestions;
        s.busy = false;
        // yeni bir şey bulunamadıysa eskiler dursun
        if !items.is_empty() {
            s.items = items;
        }
    }

    /// `r`: listenin satırlarının altındaki yer
    pub(super) fn draw_suggestions(&mut self, ui: &mut egui::Ui, r: Rect, acts: &mut Vec<Act>) {
        let Some(id) = self.page.local else { return };
        if !ui.is_rect_visible(r) {
            return;
        }
        // görünmeden istenmez
        if self.suggestions.list != id || !self.suggestions.tried {
            self.fetch_suggestions(id);
        }
        let p = theme::p();
        let q = ui.painter().clone();
        q.text(
            r.min + vec2(6.0, 24.0),
            Align2::LEFT_TOP,
            t!("Bu listeye yakışanlar", "Goes well with this playlist"),
            theme::bold(18.0),
            p.text,
        );
        let hit = Rect::from_min_size(pos2(r.right() - 40.0, r.top() + 20.0), vec2(30.0, 30.0));
        let resp = ui
            .interact(hit, ui.id().with("sugg_more"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("Başka öneriler", "Other suggestions"));
        let busy = self.suggestions.busy;
        let c = if busy {
            p.faint
        } else if resp.hovered() {
            p.accent
        } else {
            p.secondary
        };
        icons::paint(&q, Icon::Refresh, hit.shrink(7.0), c);
        if resp.clicked() && !busy {
            self.more_suggestions(id);
        }
        // eklenen ve "önerme" denen düşer, yerine sıradaki gelir
        let in_list: HashSet<u64> = self.page.tracks.iter().map(|t| t.id).collect();
        let mut left = std::mem::take(&mut self.suggestions.items);
        left.retain(|t| !in_list.contains(&t.id));
        self.suggestions.items = self.wanted(left);
        let items: Vec<Track> = self.suggestions.items.iter().take(SHOWN).cloned().collect();
        if items.is_empty() {
            let at = pos2(r.left() + 6.0, r.top() + HEAD + 4.0);
            if busy {
                let spin = Rect::from_min_size(at, vec2(22.0, 22.0));
                ui.put(spin, egui::Spinner::new());
            } else {
                let text = t!(
                    "Şu an öneri bulunamadı; yandaki okla yeniden dene.",
                    "No suggestions right now; try again with the arrow."
                );
                q.text(at, Align2::LEFT_TOP, text, theme::regular(14.0), p.secondary);
            }
            return;
        }
        let (mut add, mut play) = (None, None);
        for (i, t) in items.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(r.left(), r.top() + HEAD + i as f32 * ROW),
                vec2(r.width(), ROW),
            );
            let resp = ui.interact(row, ui.id().with(("sugg", t.id)), drag_sense(ui));
            self.drag_source(&resp, t, DragSrc::Other);
            let hov = ui.rect_contains_pointer(row) && self.drag.is_none();
            if hov || self.is_current(t) {
                q.rect_filled(row, theme::r(0.0, 8.0), if hov { p.surface } else { p.card });
            }
            let side = 42.0;
            let art = Rect::from_min_size(row.min + vec2(6.0, 6.0), vec2(side, side));
            let tex = t.art_url("t67x67").and_then(|u| self.art_tex(&u));
            widgets::art(ui, art, tex, t.id, 0.0, false);
            let cur = self.is_current(t);
            if hov {
                q.rect_filled(art, widgets::art_radius(art, 0.0), Color32::from_black_alpha(110));
                let icon = if cur && self.is_playing() {
                    Icon::Pause
                } else {
                    Icon::Play
                };
                icons::paint(&q, icon, art.shrink(13.5), Color32::WHITE);
            }
            let x = art.right() + 12.0;
            let w = row.right() - x - 170.0;
            let c = if cur { p.accent } else { p.text };
            let g = one_line(ui, t.title(), theme::bold(14.0), c, w);
            q.galley(pos2(x, row.top() + 8.0), g, c);
            let g = one_line(ui, t.artist(), theme::regular(13.0), p.secondary, w);
            q.galley(pos2(x, row.top() + 28.0), g, p.secondary);
            q.text(
                pos2(row.right() - 104.0, row.center().y),
                Align2::RIGHT_CENTER,
                fmt_time(t.duration_ms()),
                theme::regular(12.5),
                p.secondary,
            );
            // tek tıkla ekle
            let b = Rect::from_center_size(pos2(row.right() - 50.0, row.center().y), vec2(76.0, 30.0));
            let hit = ui
                .interact(b, ui.id().with(("sugg_add", t.id)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let (fill, fg) = if hit.hovered() {
                (p.accent, p.on_accent)
            } else {
                (p.surface_hi, p.text)
            };
            q.rect_filled(b, theme::r(4.0, 15.0), fill);
            q.text(
                b.center(),
                Align2::CENTER_CENTER,
                t!("Ekle", "Add"),
                theme::bold(13.0),
                fg,
            );
            if hit.clicked() {
                add = Some(t.clone());
            } else if resp
                .clone()
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                play = Some(i);
            }
            resp.context_menu(|ui| self.track_menu(ui, t, None, acts));
        }
        if let Some(t) = add {
            self.add_to_local(id, t);
        } else if let Some(i) = play {
            let from = self.origin_near(id);
            self.play_list_from(items, i, from);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u64, title: &str) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "duration": 180_000,
            "media": {"transcodings": [{
                "url": "https://x/s", "preset": "aac_160k",
                "format": {"protocol": "hls", "mime_type": "audio/mp4; codecs=\"mp4a.40.2\""}
            }]}
        }))
        .unwrap()
    }

    #[test]
    fn songs_related_to_several_come_first() {
        let l = |ids: &[u64]| {
            ids.iter()
                .map(|i| track(*i, &format!("p{i}")))
                .collect::<Vec<_>>()
        };
        let lists = vec![l(&[1, 2, 3, 4]), l(&[5, 3, 6]), l(&[7, 8, 3, 2])];
        let got = blend(lists, &HashSet::from([5]), &HashSet::from(["p8".to_owned()]));
        let ids: Vec<u64> = got.iter().map(|t| t.id).collect();
        assert_eq!(&ids[..2], &[3, 2]);
        assert!(!ids.contains(&5) && !ids.contains(&8) && ids.len() == 6);
        // aynı şarkının iki yüklemesinden biri
        let twice = vec![vec![
            track(1, "Neon Rain"),
            track(2, "Neon Rain (Remix)"),
            track(3, "Glass"),
        ]];
        assert_eq!(blend(twice, &HashSet::new(), &HashSet::new()).len(), 2);
    }
}
