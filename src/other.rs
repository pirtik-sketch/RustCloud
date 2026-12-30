//! Rust, other.rs, uygulamada çalınamayan parçanın başka yüklemesi — SoundCloud'da herkese açık bir kopyasını (ya da
//! bilgisayardaki dosyasını) arar, benzerliğe göre sıralar; seçilenler alts.json'da hatırlanır.

use crate::import::{self, Item};
use crate::lyrics::clean_title;
use crate::sc::{Res, Sc, Track};
use std::collections::HashMap;

/// Pencerede gösterilen en fazla aday
const SHOWN: usize = 8;
/// Bundan az benzeyen gösterilmez
const MIN: f32 = 0.45;
/// Sorulmadan çalınabilecek benzerlik
pub const SURE: f32 = 0.78;
/// Hatırlanan en fazla eşleşme
const KEPT: usize = 2000;

/// Uygulamada bütünü çalınamıyor: şifreli, biçimi yok ya da yalnızca 30 sn'lik önizlemesi var
pub fn needed(t: &Track) -> bool {
    !t.is_playable() || t.is_preview()
}

fn item_of(t: &Track) -> Item {
    let (artist, title) = t.scrobble_names();
    Item {
        artist,
        title,
        ms: t.duration_ms(),
    }
}

/// Adayları benzerliğe göre sırala; aynı parça, önizlemeler ve çalınamayanlar elenir
pub fn rank(t: &Track, list: impl IntoIterator<Item = Track>) -> Vec<(f32, Track)> {
    let want = item_of(t);
    let mut out: Vec<(f32, Track)> = Vec::new();
    for c in list {
        if c.id == t.id || needed(&c) || out.iter().any(|(_, x)| x.id == c.id) {
            continue;
        }
        // süresi belirgin farklıysa (canlı kayıt, uzatılmış miks) sorulmadan seçilmesin
        let off = (want.ms as f32 - c.duration_ms() as f32).abs() / want.ms.max(1) as f32;
        let mut s = import::score(&want, &c);
        if want.ms > 0 && off > 0.08 {
            s -= 0.12;
        }
        if s >= MIN {
            out.push((s.min(1.0), c));
        }
    }
    // aynıysa kendi dosyan her yüklemeden iyidir; yüklemelerde çok dinlenen öne geçer
    let weight = |(s, t): &(f32, Track)| {
        let plays = ((t.playback_count.unwrap_or(0) + 1) as f32).log10() * 0.008;
        s + plays + if t.is_file() && *s >= SURE { 1.0 } else { 0.0 }
    };
    out.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
    out.truncate(SHOWN);
    out
}

/// SoundCloud'da ara. `own`: bilgisayardaki dosyalar
pub fn find(sc: &Sc, t: &Track, own: Vec<Track>) -> Res<Vec<(f32, Track)>> {
    let item = item_of(t);
    let mut all = own;
    let first = sc.search(&item.query(), 0);
    let failed = first.as_ref().err().cloned();
    all.extend(first.unwrap_or_default());
    let mut best = rank(t, all.iter().cloned());
    if best.first().map_or(0.0, |b| b.0) < SURE {
        // sanatçı adı başka yazılmış olabilir: yalnızca şarkı adıyla
        if let Ok(more) = sc.search(&clean_title(&item.title), 0) {
            all.extend(more);
            best = rank(t, all);
        }
    }
    match failed {
        Some(e) if best.is_empty() => Err(e),
        _ => Ok(best),
    }
}

// ---------------------------------------------------------------- hatırlananlar

/// Çalınamayan parçanın numarası → yerine çalınacak parça
#[derive(Default)]
pub struct Alts {
    map: HashMap<u64, Track>,
    /// ekleniş sırası, eskiden yeniye
    order: Vec<u64>,
}

fn file() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("alts.json"))
}

impl Alts {
    pub fn load() -> Self {
        let read = |p| serde_json::from_str::<Vec<(u64, Track)>>(&std::fs::read_to_string(p).ok()?).ok();
        let list = file().and_then(read).unwrap_or_default();
        Self {
            order: list.iter().map(|x| x.0).collect(),
            map: list.into_iter().collect(),
        }
    }

    pub fn save(&self) {
        let list: Vec<(u64, &Track)> = self
            .order
            .iter()
            .filter_map(|id| Some((*id, self.map.get(id)?)))
            .collect();
        if let (Some(p), Ok(body)) = (file(), serde_json::to_string(&list)) {
            let _ = p.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(p, body);
        }
    }

    pub fn set(&mut self, id: u64, t: Track) {
        self.order.retain(|x| *x != id);
        self.order.push(id);
        self.map.insert(id, t);
        while self.order.len() > KEPT {
            let old = self.order.remove(0);
            self.map.remove(&old);
        }
    }

    pub fn forget(&mut self, id: u64) {
        self.order.retain(|x| *x != id);
        self.map.remove(&id);
    }

    /// Yerine çalınacak parça; kendisi çalınabiliyorsa None
    pub fn of(&self, t: &Track) -> Option<&Track> {
        self.map.get(&t.id).filter(|_| needed(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u64, title: &str, by: &str, secs: u64, protocol: &str) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "duration": secs * 1000, "full_duration": secs * 1000,
            "user": { "id": id + 9, "username": by },
            "media": { "transcodings": [{
                "url": "x", "preset": "aac_160k",
                "format": { "protocol": protocol, "mime_type": "audio/mp4; codecs=\"mp4a.40.2\"" }
            }] }
        }))
        .unwrap()
    }

    #[test]
    fn finds_the_open_upload_of_the_same_song() {
        let locked = t(1, "Gece Treni", "Defne Kara", 200, "ctr-encrypted-hls");
        assert!(needed(&locked));
        let r = rank(
            &locked,
            vec![
                locked.clone(),
                t(2, "Defne Kara - Gece Treni (Remix)", "DJ X", 260, "hls"),
                t(3, "Defne Kara - Gece Treni", "müzik arşivi", 201, "hls"),
                t(4, "Defne Kara - Gece Treni", "resmi", 200, "cbc-encrypted-hls"),
                t(5, "Sabah Vapuru", "Defne Kara", 200, "hls"),
                t(3, "Defne Kara - Gece Treni", "müzik arşivi", 201, "hls"),
            ],
        );
        let ids: Vec<u64> = r.iter().map(|x| x.1.id).collect();
        assert_eq!(ids.first(), Some(&3), "{r:?}");
        assert!(r[0].0 >= SURE, "{}", r[0].0);
        assert!(!ids.contains(&1) && !ids.contains(&4) && !ids.contains(&5));
        // remiks gösterilir ama kendiliğinden seçilmez
        assert!(r.iter().filter(|x| x.1.id == 2).all(|x| x.0 < SURE));
        assert_eq!(ids.iter().filter(|i| **i == 3).count(), 1);
    }

    #[test]
    fn a_much_longer_copy_is_not_taken_blindly() {
        let locked = t(1, "Gece Treni", "Defne Kara", 200, "ctr-encrypted-hls");
        let r = rank(
            &locked,
            vec![t(2, "Gece Treni", "Defne Kara", 420, "progressive")],
        );
        assert!(r.first().map_or(true, |x| x.0 < SURE), "{r:?}");
    }

    #[test]
    fn choices_are_remembered_only_while_needed() {
        let mut a = Alts::default();
        let locked = t(1, "A", "B", 100, "ctr-encrypted-hls");
        a.set(1, t(3, "A", "C", 100, "hls"));
        assert_eq!(a.of(&locked).map(|t| t.id), Some(3));
        // SoundCloud sonradan açarsa kendisi çalar
        assert!(a.of(&t(1, "A", "B", 100, "hls")).is_none());
        a.forget(1);
        assert!(a.of(&locked).is_none());
    }
}
