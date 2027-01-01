//! Rust, app/setmode.rs, çalan parçanın yan bilgisi — setlerde bölümler ve "kaldığın yer", dalga formunun üstünden akan
//! zamanlı yorumlar. Bölüm listesi açıklamadan, orada yoksa yorumlardan okunur (bkz. chapters.rs).

use super::now::{Lazy, NowTab};
use super::pages::Act;
use super::widgets::{self, one_line};
use super::{App, Msg, NoticeAct};
use crate::chapters::{self, Tracklist};
use crate::icons::{self, Icon};
use crate::import;
use crate::local;
use crate::sc::{Comment, Res, Track};
use crate::theme;
use crate::util::fmt_time;
use eframe::egui::{self, pos2, vec2, Id, LayerId, Order, Rect, RichText, Sense, Stroke};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Bu kadar uzun parçalarda yorumlarda da parça listesi aranır
const LONG: u64 = local::PLACE_MIN;
/// Uzun parçada okunan en fazla yorum sayfası
const COMMENT_PAGES: usize = 3;
/// Bir yorumun ekranda kalma süresi: başka yorum beklerken en az, beklemezken en çok
const FLOW_MIN: u64 = 2300;
const FLOW_MAX: u64 = 5000;
/// Dalga formunda gösterilen en fazla yorum noktası
const DOTS_MAX: usize = 160;
/// Kalınan yer çalarken bu sıklıkta kaydedilir
const PLACE_EVERY: Duration = Duration::from_secs(30);

/// Bir bölümün SoundCloud'daki karşılığı
pub(super) enum Found {
    Searching,
    Added,
}

#[derive(Default)]
pub(super) struct SetInfo {
    id: Option<u64>,
    pub list: Option<Tracklist>,
    /// liste bir yorumdan geldiyse yazanın adı
    by: Option<String>,
    /// yorumlar/açıklama istendi
    asked: bool,
    found: HashMap<usize, Found>,
    /// zamana göre sıralı yorumlar
    flow: Vec<Bubble>,
    /// ekrandaki yorum ve göründüğü an
    shown: Option<(usize, Instant)>,
}

impl SetInfo {
    /// Yazı tipi denetimi için: bölüm adları ve akan yorumlar
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        let chapters = self.list.iter().flat_map(|l| &l.items);
        chapters
            .map(|c| c.title.as_str())
            .chain(self.flow.iter().map(|b| b.text.as_str()))
    }
}

/// Akan bir yorum
#[derive(Clone, Debug, PartialEq)]
struct Bubble {
    ms: u64,
    id: u64,
    name: String,
    text: String,
    avatar: Option<String>,
}

/// Gösterilmeye değer zamanlı yorumlar, zaman sırasında
fn bubbles(list: &[Comment], dur: u64) -> Vec<Bubble> {
    let mut v: Vec<Bubble> = list
        .iter()
        .filter_map(|c| {
            let ms = c.timestamp.filter(|ms| *ms < dur)?;
            let text = c.body.split_whitespace().collect::<Vec<_>>().join(" ");
            let low = text.to_lowercase();
            // başkasına yanıtlar ve reklam bağlantıları akmasın
            if text.starts_with('@') || low.contains("http") || low.contains("www.") {
                return None;
            }
            Some(Bubble {
                ms,
                id: c.id,
                name: c.user.as_ref().map(|u| u.username.clone()).unwrap_or_default(),
                text: text.chars().take(160).collect(),
                avatar: c.user.as_ref().and_then(|u| u.avatar_url.clone()),
            })
        })
        .collect();
    v.sort_by_key(|b| b.ms);
    v
}

/// Şu an hangi yorum görünmeli. `shown`: (ekrandaki, kaç ms'dir ekranda)
fn pick(flow: &[Bubble], pos: u64, shown: Option<(usize, u64)>) -> Option<usize> {
    let next = flow
        .partition_point(|b| b.ms <= pos)
        .checked_sub(1)
        .filter(|i| pos - flow[*i].ms < FLOW_MAX);
    match shown {
        Some((i, on)) if on < FLOW_MIN && i < flow.len() => Some(i),
        // aynı yorum süresini doldurduysa geri gelmesin
        Some((i, on)) if next == Some(i) && on >= FLOW_MAX => None,
        _ => next,
    }
}

impl App {
    /// Her karede: parça değiştiyse bölümleri oku, gerekiyorsa yorumları iste, kalınan yeri kaydet
    pub(super) fn tick_set(&mut self) {
        let Some(t) = self.current().cloned() else {
            if self.set.id.is_some() {
                self.set = SetInfo::default();
            }
            return;
        };
        if self.set.id != Some(t.id) {
            let text = t.description.as_deref().unwrap_or("");
            self.set = SetInfo {
                id: Some(t.id),
                list: chapters::parse(text, t.duration_ms()),
                ..Default::default()
            };
        }
        let playing = self.is_playing();
        if !self.set.asked && (playing || self.now.open) {
            self.set.asked = true;
            self.fetch_track_info(&t);
        }
        if playing && t.duration_ms() >= LONG && self.place_saved.elapsed() > PLACE_EVERY {
            self.remember_place();
        }
    }

    fn fetch_track_info(&mut self, t: &Track) {
        let (id, dur) = (t.id, t.duration_ms());
        let search = dur >= LONG && self.set.list.is_none();
        let no_text = t.description.as_deref().map_or(true, |d| d.trim().is_empty());
        let ready = match &self.now.comments {
            Some((c, Lazy::Ready(list))) if *c == id => Some(bubbles(list, dur)),
            _ => None,
        };
        if let Some(b) = ready {
            self.set.flow = b;
            if !search {
                return;
            }
        } else if !self.settings.flow_comments && !search {
            return;
        }
        if !matches!(&self.now.comments, Some((c, _)) if *c == id) {
            self.now.comments = Some((id, Lazy::Loading));
        }
        let sc = self.sc.clone();
        self.spawn(move || {
            let mut list = None;
            if search && no_text {
                // listelerden gelen parçada açıklama olmayabilir
                let text = sc.track_by_id(id).ok().and_then(|t| t.description);
                list = text.and_then(|d| chapters::parse(&d, dur));
            }
            let mut by = None;
            let comments = sc.comments(id).map(|(mut all, mut next)| {
                let mut hit = None;
                for page in 0..COMMENT_PAGES {
                    if !search || list.is_some() {
                        break;
                    }
                    hit = chapters::from_comments(all.iter().map(|c| c.body.as_str()), dur);
                    let Some(href) = next.take().filter(|_| hit.is_none() && page + 1 < COMMENT_PAGES) else {
                        break;
                    };
                    let Ok((more, after)) = sc.comments_next(&href) else {
                        break;
                    };
                    all.extend(more);
                    next = after;
                }
                if let Some((i, l)) = hit {
                    list = Some(l);
                    by = all[i].user.as_ref().map(|u| u.username.clone());
                }
                all
            });
            Msg::TrackInfo {
                id,
                list,
                by,
                comments,
            }
        });
    }

    pub(super) fn track_info(
        &mut self,
        id: u64,
        list: Option<Tracklist>,
        by: Option<String>,
        res: Res<Vec<Comment>>,
    ) {
        if self.set.id != Some(id) {
            return;
        }
        let dur = self.current().map_or(0, Track::duration_ms);
        if let Ok(l) = &res {
            self.set.flow = bubbles(l, dur);
        }
        if self.set.list.is_none() {
            self.set.list = list;
            self.set.by = by;
        }
        self.now.comments = Some((id, super::lazy(res)));
    }

    // ---------- bölümler ----------

    /// Şu an çalan bölümün adı
    pub(super) fn chapter_now(&self) -> Option<&str> {
        let l = self.set.list.as_ref()?;
        l.at(self.pos_ms()).map(|i| l.items[i].title.as_str())
    }

    /// Önceki/sonraki bölüme geç; bölüm yoksa `false`
    pub(super) fn chapter_step(&mut self, forward: bool) -> bool {
        let Some(l) = self.set.list.as_ref().filter(|l| l.timed) else {
            return false;
        };
        let to = l.jump(self.pos_ms(), forward);
        let to = to.or((!forward).then_some(0));
        if let Some(ms) = to {
            self.seek_ms(ms);
        }
        true
    }

    /// Setteki şarkıyı SoundCloud'da bul: eminse listeye ekle, değilse aramayı aç
    fn find_chapter(&mut self, i: usize) {
        let (Some(id), Some(title)) = (
            self.set.id,
            self.set
                .list
                .as_ref()
                .and_then(|l| l.items.get(i))
                .map(|c| c.title.clone()),
        ) else {
            return;
        };
        self.set.found.insert(i, Found::Searching);
        let sc = self.sc.clone();
        self.spawn(move || {
            let hit = import::parse_text(&title).into_iter().next().and_then(|item| {
                let list = sc.search(&item.query(), 0).ok()?;
                import::best(&item, list).filter(|(score, _)| *score >= import::SURE)
            });
            Msg::ChapterFound {
                id,
                i,
                title,
                track: hit.map(|h| Box::new(h.1)),
            }
        });
    }

    pub(super) fn chapter_found(&mut self, id: u64, i: usize, title: String, track: Option<Box<Track>>) {
        let here = self.set.id == Some(id);
        match track {
            Some(t) => {
                if here {
                    self.set.found.insert(i, Found::Added);
                }
                self.quick_add(*t);
            }
            None => {
                if here {
                    self.set.found.remove(&i);
                }
                self.search_for(title);
                self.notify(
                    t!(
                        "Bundan emin olamadım; sen seç diye aramayı açtım",
                        "Not sure which one it is, so here's the search"
                    ),
                    false,
                );
            }
        }
    }

    fn search_for(&mut self, q: String) {
        self.query = q;
        self.submit_search();
    }

    /// "Şimdi çalıyor"daki Set sekmesi
    pub(super) fn set_tab(&mut self, ui: &mut egui::Ui, t: &Track, acts: &mut Vec<Act>) {
        let p = theme::p();
        let Some(list) = self.set.list.clone() else {
            ui.label(
                RichText::new(t!(
                    "Bu parçada bölüm listesi yok.",
                    "This track has no chapter list."
                ))
                .size(14.0)
                .color(p.secondary),
            );
            return;
        };
        widgets::hrow(ui, 32.0, |ui| {
            let n = tf!("{} bölüm", "{} chapters", list.items.len());
            let from = match &self.set.by {
                Some(by) => tf!("{} adlı dinleyicinin yorumundan", "from a comment by {}", by),
                None => t!("açıklamadan", "from the description").to_owned(),
            };
            ui.label(RichText::new(n).font(theme::bold(15.0)).color(p.text));
            ui.label(RichText::new(from).size(12.5).color(p.secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::pill(ui, t!("Hepsini listeye çevir", "Turn into a playlist"), false)
                    .on_hover_text(t!(
                        "Setteki şarkıları SoundCloud'da bulup liste yap",
                        "Find the songs of this set on SoundCloud and make a playlist"
                    ))
                    .clicked()
                {
                    let songs: Vec<&str> = list
                        .items
                        .iter()
                        .map(|c| c.title.as_str())
                        .filter(|t| !chapters::is_unknown(t))
                        .collect();
                    let text = songs.join("\n");
                    self.close_now();
                    self.open_importer(text);
                }
            });
        });
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .id_salt("set_list")
            .auto_shrink(false)
            .show(ui, |ui| self.chapter_rows(ui, t, &list, usize::MAX, acts));
    }

    /// Bölüm satırları (Set sekmesi ve parça sayfası). Tıklayınca oradan çalar.
    pub(super) fn chapter_rows(
        &mut self,
        ui: &mut egui::Ui,
        t: &Track,
        list: &Tracklist,
        max: usize,
        acts: &mut Vec<Act>,
    ) {
        let p = theme::p();
        let playing = self.current_id() == Some(t.id);
        let cur = list.at(self.pos_ms()).filter(|_| playing);
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, c) in list.items.iter().enumerate().take(max) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
            if !ui.is_rect_visible(r) {
                continue;
            }
            let hov = ui.rect_contains_pointer(r);
            let on = cur == Some(i);
            if on || hov {
                let fill = if on { p.surface } else { p.card };
                ui.painter().rect_filled(r, theme::r(2.0, 10.0), fill);
            }
            if on {
                // bölümün ne kadarı geçti
                let end = list
                    .items
                    .get(i + 1)
                    .map_or(t.duration_ms(), |n| n.ms)
                    .max(c.ms + 1);
                let f = self.pos_ms().saturating_sub(c.ms) as f32 / (end - c.ms) as f32;
                let line = Rect::from_min_max(
                    pos2(r.left() + 10.0, r.bottom() - 3.0),
                    pos2(
                        r.left() + 10.0 + (r.width() - 20.0) * f.min(1.0),
                        r.bottom() - 1.0,
                    ),
                );
                ui.painter().rect_filled(line, 1.0, p.accent);
            }
            let (label, lw) = if list.timed {
                (fmt_time(c.ms), 64.0)
            } else {
                (format!("{}", i + 1), 34.0)
            };
            ui.painter().text(
                pos2(r.left() + 12.0, r.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                theme::bold(13.0),
                if on { p.accent } else { p.secondary },
            );
            let unknown = chapters::is_unknown(&c.title);
            let state = self.set.found.get(&i).filter(|_| playing);
            let tools = if unknown || !(hov || state.is_some()) {
                12.0
            } else {
                68.0
            };
            let font = if on {
                theme::bold(14.0)
            } else {
                theme::regular(14.0)
            };
            let g = one_line(ui, &c.title, font, p.text, r.width() - lw - tools - 6.0);
            let at = pos2(r.left() + lw + 6.0, r.center().y - g.size().y / 2.0);
            ui.painter().galley(at, g, p.text);
            if !unknown && (hov || state.is_some()) {
                let slot = |k: f32| {
                    Rect::from_center_size(pos2(r.right() - 20.0 - k * 28.0, r.center().y), vec2(26.0, 26.0))
                };
                match state {
                    Some(Found::Searching) => {
                        ui.put(slot(0.0).shrink(5.0), egui::Spinner::new().size(16.0));
                    }
                    Some(Found::Added) => {
                        icons::paint(ui.painter(), Icon::Check, slot(0.0).shrink(7.0), p.accent)
                    }
                    None => {
                        let id = ui.id().with(("ch_add", t.id, i));
                        if playing
                            && widgets::hit_icon(ui, slot(0.0), id, Icon::Plus, p.text, p.accent)
                                .on_hover_text(t!(
                                    "Şarkıyı bul ve listeme ekle",
                                    "Find this song and add it to my list"
                                ))
                                .clicked()
                        {
                            self.find_chapter(i);
                        }
                    }
                }
                let id = ui.id().with(("ch_find", t.id, i));
                let k = if playing { 1.0 } else { 0.0 };
                if widgets::hit_icon(ui, slot(k), id, Icon::Search, p.secondary, p.text)
                    .on_hover_text(t!("SoundCloud'da ara", "Search SoundCloud"))
                    .clicked()
                {
                    acts.push(Act::Search(c.title.clone()));
                }
            }
            if list.timed && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                acts.push(Act::PlayFrom(Box::new(t.clone()), c.ms));
            }
        }
    }

    /// Parçayı verilen andan çal
    pub(super) fn play_from(&mut self, t: Track, ms: u64) {
        if self.current_id() == Some(t.id) {
            self.seek_ms(ms);
            if self.pstat.gen == self.gen && self.pstat.active && self.pstat.paused {
                self.player.toggle();
            }
            return;
        }
        if self.jam_locked() {
            return;
        }
        let id = t.id;
        self.play_list(vec![t], 0);
        if self.current_id() == Some(id) {
            self.resume_pos = Some((id, ms));
        }
    }

    // ---------- kaldığın yer ----------

    /// Uzun kaydın kalınan yerini sakla (parça değişirken, çıkarken ve çalarken ara ara)
    pub(super) fn remember_place(&mut self) {
        self.place_saved = Instant::now();
        if !self.settings.keep_places {
            return;
        }
        let Some(t) = self.current().cloned() else { return };
        if self.loading && self.resume_pos.is_none() {
            return;
        }
        let ms = self.pos_ms();
        if local::keep_place(&mut self.places, &t, ms) {
            local::save_places(&self.places);
        }
    }

    pub(super) fn forget_place(&mut self, id: u64) {
        if local::forget_place(&mut self.places, id) {
            local::save_places(&self.places);
        }
    }

    /// Yeni başlayan uzun kaydı kalınan yerden sürdür
    pub(super) fn resume_place(&mut self) {
        if !self.settings.keep_places || self.jam.active() {
            return;
        }
        let id = self.current_id();
        let Some(ms) = self.places.iter().find(|p| Some(p.track.id) == id).map(|p| p.ms) else {
            return;
        };
        let ms = ms.saturating_sub(3000);
        self.player.seek(Duration::from_millis(ms));
        self.notify_with(
            tf!(
                "Kaldığın yerden sürüyor: {}",
                "Picking up where you left off: {}",
                fmt_time(ms)
            ),
            vec![(t!("Baştan çal", "Start over"), NoticeAct::StartOver)],
        );
    }

    /// Bildirimdeki "Baştan çal"
    pub(super) fn start_over(&mut self) {
        if let Some(id) = self.current_id() {
            self.forget_place(id);
            self.seek_ms(0);
        }
    }

    /// Kalınan yer, 0..1
    pub(super) fn place_frac(&self, t: &Track) -> Option<f32> {
        if t.duration_ms() < LONG {
            return None;
        }
        let p = self.places.iter().find(|p| p.track.id == t.id)?;
        Some((p.ms as f32 / t.duration_ms() as f32).clamp(0.02, 1.0))
    }

    /// Kapağın altındaki ince "ne kadarı dinlendi" çizgisi
    pub(super) fn place_line(&self, pt: &egui::Painter, art: Rect, t: &Track) {
        let Some(f) = self.place_frac(t) else { return };
        let m = (art.width() * 0.06).max(3.0);
        let line = Rect::from_min_max(
            pos2(art.left() + m, art.bottom() - m - 3.0),
            pos2(art.right() - m, art.bottom() - m),
        );
        pt.rect_filled(line, 1.5, egui::Color32::from_black_alpha(150));
        let done = Rect::from_min_size(line.min, vec2(line.width() * f, line.height()));
        pt.rect_filled(done, 1.5, theme::p().accent);
    }

    // ---------- akan yorumlar ----------

    pub(super) fn set_flow(&mut self, on: bool) {
        self.settings.flow_comments = on;
        self.set.asked = false; // kapalıyken istenmemiş olabilir
        self.set.shown = None;
        self.save_settings();
    }

    /// Dalga formundaki bölüm çizgileri ve yorum noktaları
    pub(super) fn timeline_marks(&self, pt: &egui::Painter, bar: Rect, dur: u64) {
        if dur == 0 || self.set.id != self.current_id() {
            return;
        }
        let p = theme::p();
        let at = |ms: u64| bar.left() + ms as f32 / dur as f32 * bar.width();
        if let Some(l) = self.set.list.as_ref().filter(|l| l.timed) {
            for c in l.items.iter().filter(|c| c.ms > 0) {
                let x = at(c.ms);
                let y = (bar.top() - 2.0)..=(bar.bottom() + 2.0);
                pt.vline(x, y, Stroke::new(1.0_f32, theme::fade(p.text, 0.45)));
            }
        }
        if !self.settings.flow_comments {
            return;
        }
        let step = self.set.flow.len().div_ceil(DOTS_MAX).max(1);
        for (i, b) in self.set.flow.iter().enumerate() {
            let on = self.set.shown.is_some_and(|s| s.0 == i);
            if !on && i % step != 0 {
                continue;
            }
            let c = pos2(at(b.ms), bar.bottom() + 4.0);
            let (r, col) = if on {
                (3.0, p.accent)
            } else {
                (1.6, theme::fade(p.secondary, 0.5))
            };
            pt.circle_filled(c, r, col);
        }
    }

    /// İmlecin altındaki an: süre, bölüm adı ve oradaki yorum
    pub(super) fn timeline_tip(&self, ctx: &egui::Context, bar: Rect, x: f32, ms: u64, dur: u64) {
        let p = theme::p();
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = 340.0;
        job.wrap.max_rows = 3;
        let mut add = |text: &str, font, color| job.append(text, 0.0, egui::TextFormat::simple(font, color));
        add(&fmt_time(ms), theme::bold(11.5), p.text);
        if let Some(t) = self.dj_tip(ms) {
            add(&format!("  {t}"), theme::regular(11.5), p.accent);
        }
        if self.set.id == self.current_id() {
            if let Some(l) = &self.set.list {
                if let Some(i) = l.at(ms) {
                    add(&format!("  {}", l.items[i].title), theme::regular(11.5), p.text);
                }
            }
            // imlece 4 pikselden yakın yorum
            let near = (dur as f32 * 4.0 / bar.width().max(1.0)) as u64;
            let flow = self.set.flow.iter().filter(|_| self.settings.flow_comments);
            if let Some(b) = flow
                .filter(|b| b.ms.abs_diff(ms) <= near)
                .min_by_key(|b| b.ms.abs_diff(ms))
            {
                add(&format!("\n{}  ", b.name), theme::bold(11.5), p.accent);
                add(&b.text, theme::regular(11.5), p.secondary);
            }
        }
        let pt = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("timeline_tip")));
        let g = pt.layout_job(job);
        let size = g.size() + vec2(16.0, 9.0);
        let screen = ctx.screen_rect();
        let left = (x - size.x / 2.0).clamp(screen.left() + 6.0, (screen.right() - size.x - 6.0).max(6.0));
        let r = Rect::from_min_size(pos2(left, bar.top() - size.y - 3.0), size);
        pt.rect_filled(r, theme::r(2.0, 8.0), p.popup);
        pt.rect_stroke(r, theme::r(2.0, 8.0), Stroke::new(1.0_f32, p.outline));
        pt.galley(r.min + vec2(8.0, 4.5), g, p.text);
    }

    /// Çalınan ana denk gelen yorumu alt çubuğun hemen üstünde göster
    pub(super) fn flow_bubble(&mut self, ctx: &egui::Context, bar: Rect) {
        let t = self.current().cloned();
        let Some(t) = t.filter(|t| self.settings.flow_comments && self.set.id == Some(t.id)) else {
            return;
        };
        // parça sayfasında aynı yorum zaten büyük dalga formunun altında görünüyor
        let on_page = !self.now.open && self.page.track.as_ref().is_some_and(|x| x.id == t.id);
        let pos = self.pos_ms();
        let on = self.set.shown.map(|(i, at)| (i, at.elapsed().as_millis() as u64));
        let want = if on_page || !self.is_playing() {
            on.filter(|(_, ms)| *ms < FLOW_MIN).map(|s| s.0)
        } else {
            pick(&self.set.flow, pos, on)
        };
        match (want, on) {
            (Some(i), Some((j, _))) if i == j => {}
            (Some(i), _) => self.set.shown = Some((i, Instant::now())),
            (None, _) => {
                // süresi dolan yorum hemen yeniden seçilmesin diye anı geçene dek hatırlanır
                let gone = self.set.shown.and_then(|(i, _)| self.set.flow.get(i));
                if gone.map_or(true, |b| pos < b.ms || pos - b.ms >= FLOW_MAX) {
                    self.set.shown = None;
                }
                return;
            }
        }
        let Some((i, since)) = self.set.shown else { return };
        let Some(b) = self.set.flow.get(i).cloned() else {
            return;
        };
        let on = since.elapsed().as_millis() as f32;
        let k = (on / 180.0).min((FLOW_MAX as f32 - on) / 350.0).clamp(0.0, 1.0);
        let p = theme::p();
        let me = Id::new("flow_bubble");
        let pt = ctx.layer_painter(LayerId::new(Order::Middle, me));
        let mut job = egui::text::LayoutJob::default();
        job.wrap = egui::text::TextWrapping::truncate_at_width(420.0);
        let mut add = |text: &str, font, c| job.append(text, 0.0, egui::TextFormat::simple(font, c));
        add(&b.name, theme::bold(12.5), p.accent);
        add(&format!("  {}", b.text), theme::regular(12.5), p.text);
        let g = pt.layout_job(job);
        let size = vec2(g.size().x + 48.0, 32.0);
        let x = bar.left() + b.ms as f32 / t.duration_ms().max(1) as f32 * bar.width();
        let left = (x - 18.0).clamp(bar.left() - 10.0, (bar.right() - size.x).max(bar.left()));
        let top = ctx.screen_rect().bottom() - super::playerbar::bar_h() - size.y - 8.0 + (1.0 - k) * 8.0;
        let r = Rect::from_min_size(pos2(left, top), size);
        if widgets::covered(ctx, r, me) {
            return ctx.request_repaint_after(Duration::from_millis(250));
        }
        widgets::shadow(&pt, r, 16.0, 16.0, (90.0 * k) as u8);
        pt.rect_filled(r, 16.0, theme::fade(p.popup, k));
        pt.rect_stroke(r, 16.0, Stroke::new(1.0_f32, theme::fade(p.outline, k)));
        let av = Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), vec2(22.0, 22.0));
        let url = b.avatar.as_ref().map(|u| u.replacen("-large.", "-t67x67.", 1));
        match url.and_then(|u| self.art_tex(&u)) {
            Some(tex) => {
                let mut shape =
                    egui::epaint::RectShape::filled(av, 11.0, theme::fade(egui::Color32::WHITE, k));
                shape.fill_texture_id = tex;
                shape.uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                pt.add(shape);
            }
            None => {
                pt.circle_filled(av.center(), 11.0, theme::fade(widgets::placeholder(b.id), k));
            }
        }
        let at = pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0);
        pt.add(egui::epaint::TextShape::new(at, g, p.text).with_opacity_factor(k));
        if k < 1.0 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    /// Set sekmesi görünsün mü
    pub(super) fn has_chapters(&self) -> bool {
        self.set.id == self.current_id() && self.set.list.is_some()
    }

    pub(super) fn open_set(&mut self) {
        self.open_now(NowTab::Set);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(ms: Option<u64>, body: &str) -> Comment {
        serde_json::from_value(serde_json::json!({
            "id": 1, "body": body, "timestamp": ms, "created_at": null, "user": {"username": "a"}
        }))
        .unwrap()
    }

    #[test]
    fn only_comments_worth_showing() {
        let list = [
            c(Some(9000), "ikinci\n\n  satır"),
            c(Some(1000), "ilk"),
            c(None, "zamansız"),
            c(Some(99_000), "parçadan sonra"),
            c(Some(2000), "@kaan sağ ol"),
            c(Some(3000), "gel https://reklam.example"),
        ];
        let b = bubbles(&list, 60_000);
        let got: Vec<_> = b.iter().map(|b| (b.ms, b.text.as_str())).collect();
        assert_eq!(got, [(1000, "ilk"), (9000, "ikinci satır")]);
    }

    #[test]
    fn comments_take_turns() {
        let b = bubbles(
            &[c(Some(1000), "a"), c(Some(1500), "b"), c(Some(9000), "c")],
            60_000,
        );
        assert_eq!(pick(&b, 500, None), None);
        assert_eq!(pick(&b, 1100, None), Some(0));
        // yenisi gelse de ilki okunacak kadar kalır
        assert_eq!(pick(&b, 1600, Some((0, 600))), Some(0));
        assert_eq!(pick(&b, 3500, Some((0, FLOW_MIN))), Some(1));
        // süresi dolan gider, tekrar gelmez
        assert_eq!(pick(&b, 5900, Some((1, FLOW_MAX))), None);
        assert_eq!(pick(&b, 7000, Some((1, FLOW_MAX + 600))), None);
        assert_eq!(pick(&b, 9100, Some((1, FLOW_MAX + 2700))), Some(2));
        // geri sarınca aynı yorum yeniden
        assert_eq!(pick(&b, 1100, Some((2, FLOW_MAX))), Some(0));
        assert_eq!(pick(&[], 1100, Some((2, 10))), None);
    }
}
