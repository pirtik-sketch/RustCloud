//! Rust, local.rs, hesap gerektirmeyen kişisel veriler — listeler, beğeniler, takip edilenler, önerilmeyecekler ve
//! "kaldığın yerden devam" kaydı. Hepsi yalnızca bu bilgisayarda (playlists/likes/follows/blocked/resume.json);
//! SoundCloud yazma isteklerini engellediği için uygulama içi beğeni ve takip de burada tutulur.

use crate::sc::Track;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::HashSet;

/// Bir yerel listede en fazla bu kadar parça
pub const LIST_MAX: usize = 2000;
/// Devam kaydında saklanan en fazla sıra uzunluğu
pub const RESUME_MAX: usize = 300;

/// Listenin gösterilme ve çalınma sırası
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Sort {
    /// kullanıcının kurduğu sıra
    #[default]
    Own,
    Title,
    Artist,
    Length,
    /// bu bilgisayarda en çok dinlenen
    Plays,
    /// en son dinlenen
    Recent,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct LocalList {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub tracks: Vec<Track>,
    /// listeye eklenen parçalar kendiliğinden çevrimdışı saklansın
    #[serde(default)]
    pub offline: bool,
    /// kullanıcının seçtiği kapak (files::ART ile başlayan adres)
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub sort: Sort,
    /// sıralama tersten
    #[serde(default)]
    pub down: bool,
    /// kendini yenileyen listenin kuralı; parçaları elle değişmez
    #[serde(default)]
    pub rule: Option<crate::rules::Rule>,
}

/// Uygulama içinde takip edilen sanatçı
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Artist {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

impl Artist {
    pub fn of(t: &Track) -> Option<Self> {
        let u = t.user.as_ref()?;
        Some(Self {
            id: u.id?,
            name: u.username.clone(),
            avatar: u.avatar_url.clone(),
            url: u.permalink_url.clone(),
        })
    }
}

impl LocalList {
    pub fn art_url(&self) -> Option<String> {
        self.cover
            .clone()
            .or_else(|| self.tracks.iter().find_map(|t| t.art_url("t300x300")))
    }

    /// Mozaik kapak için dört farklı küçük kapak; o kadar yoksa tek büyük kapak
    pub fn covers(&self) -> Vec<String> {
        if let Some(c) = &self.cover {
            return vec![c.clone()];
        }
        let mut v: Vec<String> = Vec::new();
        for t in &self.tracks {
            if let Some(u) = t.art_url("large") {
                if !v.contains(&u) {
                    v.push(u);
                }
            }
            if v.len() == 4 {
                return v;
            }
        }
        self.art_url().into_iter().collect()
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Resume {
    pub queue: Vec<Track>,
    pub cur: usize,
    pub pos_ms: u64,
}

/// Uzun bir kayıtta (set, miks, podcast) kalınan yer
#[derive(Clone, Serialize, Deserialize)]
pub struct Place {
    pub track: Track,
    pub ms: u64,
}

/// Bu kadar uzun kayıtlarda kalınan yer hatırlanır
pub const PLACE_MIN: u64 = 10 * 60_000;
/// Hatırlanan en fazla kayıt
const PLACES_MAX: usize = 100;
/// Başta ve sonda bu kadarı sayılmaz
const PLACE_HEAD: u64 = 60_000;
const PLACE_TAIL: u64 = 90_000;

/// Kalınan yeri listenin başına yaz; sona gelindiyse unut. Değiştiyse `true`
pub fn keep_place(v: &mut Vec<Place>, t: &Track, ms: u64) -> bool {
    let dur = t.duration_ms();
    if dur < PLACE_MIN || ms < PLACE_HEAD {
        return false;
    }
    if ms + PLACE_TAIL >= dur {
        return forget_place(v, t.id);
    }
    v.retain(|p| p.track.id != t.id);
    let track = t.clone();
    v.insert(0, Place { track, ms });
    v.truncate(PLACES_MAX);
    true
}

pub fn forget_place(v: &mut Vec<Place>, id: u64) -> bool {
    let n = v.len();
    v.retain(|p| p.track.id != id);
    v.len() != n
}

fn path(name: &str) -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join(name))
}

fn load_json<T: DeserializeOwned + Default>(name: &str) -> T {
    path(name)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<T>(&t).ok())
        .unwrap_or_default()
}

fn save_json<T: Serialize + ?Sized>(name: &str, v: &T) {
    let Some(p) = path(name) else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(body) = serde_json::to_string(v) {
        // önce geçici dosyaya yaz, sonra taşı: yazarken kapanırsa eski dosya bozulmaz
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, body).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

pub fn load_lists() -> Vec<LocalList> {
    let mut lists: Vec<LocalList> = load_json("playlists.json");
    for l in &mut lists {
        // seçilen kapağın dosyası silinmişse parçaların kapağına dönülür
        let file = l.cover.as_ref().and_then(|c| c.strip_prefix(crate::files::ART));
        if file.is_some_and(|f| !std::path::Path::new(f).exists()) {
            l.cover = None;
        }
    }
    lists
}

pub fn save_lists(lists: &[LocalList]) {
    save_json("playlists.json", lists);
}

pub fn load_resume() -> Resume {
    load_json("resume.json")
}

pub fn save_resume(r: &Resume) {
    save_json("resume.json", r);
}

pub fn load_places() -> Vec<Place> {
    load_json("places.json")
}

pub fn save_places(v: &[Place]) {
    save_json("places.json", v);
}

pub fn load_likes() -> Vec<Track> {
    load_json("likes.json")
}

pub fn save_likes(v: &[Track]) {
    save_json("likes.json", v);
}

pub fn load_follows() -> Vec<Artist> {
    load_json("follows.json")
}

pub fn save_follows(v: &[Artist]) {
    save_json("follows.json", v);
}

pub fn load_blocked() -> HashSet<u64> {
    load_json("blocked.json")
}

pub fn save_blocked(v: &HashSet<u64>) {
    save_json("blocked.json", v);
}

/// Çevrimdışı parçaların bilgileri (ses dosyaları cache.rs'te)
pub fn load_offline() -> Vec<Track> {
    load_json("offline.json")
}

pub fn save_offline(v: &[Track]) {
    save_json("offline.json", v);
}

/// Yeni liste için boş kimlik
pub fn next_id(lists: &[LocalList]) -> u64 {
    lists.iter().map(|l| l.id).max().unwrap_or(0) + 1
}

/// `from`daki öğeyi `to` aralığının önüne taşır (`to` = 0..=len; sürükle-bırakın bıraktığı yer).
/// Öğenin yeni indeksini döndürür.
pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) -> usize {
    if from >= v.len() {
        return from;
    }
    let to = to.min(v.len());
    let at = if to > from { to - 1 } else { to };
    let x = v.remove(from);
    v.insert(at, x);
    at
}

// ---------------------------------------------------------------- yedek

/// Tek dosyalık yedek: hesap olmadan biriken her şey (oturum anahtarı ve ayarlar dahil değil)
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Backup {
    pub rustcloud_backup: u32,
    pub lists: Vec<LocalList>,
    pub likes: Vec<Track>,
    pub follows: Vec<Artist>,
    pub blocked: Vec<u64>,
    pub notes: Vec<crate::notes::Note>,
}

impl Backup {
    /// Dosya metninden; RustCloud yedeği değilse None
    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str::<Backup>(text)
            .ok()
            .filter(|b| b.rustcloud_backup > 0)
    }

    /// Yedeği eldekilerle birleştirir (hiçbir şeyi silmez) → (eklenen liste, eklenen parça, eklenen sanatçı)
    pub fn merge(
        self,
        lists: &mut Vec<LocalList>,
        likes: &mut Vec<Track>,
        follows: &mut Vec<Artist>,
        blocked: &mut HashSet<u64>,
    ) -> (usize, usize, usize) {
        let (mut nl, mut nt, mut na) = (0, 0, 0);
        for l in self.lists {
            let i = match lists.iter().position(|x| x.name == l.name) {
                Some(i) => i,
                None => {
                    nl += 1;
                    lists.push(LocalList {
                        id: next_id(lists),
                        name: l.name.clone(),
                        offline: l.offline,
                        cover: l.cover,
                        sort: l.sort,
                        down: l.down,
                        rule: l.rule,
                        ..LocalList::default()
                    });
                    lists.len() - 1
                }
            };
            for t in l.tracks {
                nt += usize::from(add_track(&mut lists[i], t));
            }
        }
        for t in self.likes {
            if likes.iter().all(|x| x.id != t.id) {
                likes.push(t);
                nt += 1;
            }
        }
        for a in self.follows {
            if follows.iter().all(|x| x.id != a.id) {
                follows.push(a);
                na += 1;
            }
        }
        blocked.extend(self.blocked);
        (nl, nt, na)
    }
}

/// İndirilenler klasörü; yoksa ayar klasörü
pub fn export_dir() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    let home = std::env::var_os("USERPROFILE");
    #[cfg(not(windows))]
    let home = std::env::var_os("HOME");
    home.map(|h| std::path::PathBuf::from(h).join("Downloads"))
        .filter(|d| d.is_dir())
        .or_else(crate::session::config_dir)
}

/// Dosya adında sorun çıkaran karakterleri temizler
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " ._-".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.trim_matches(['.', ' ']).chars().take(80).collect();
    if s.is_empty() {
        "liste".into()
    } else {
        s
    }
}

/// Listeye ekler; zaten varsa false
pub fn add_track(list: &mut LocalList, t: Track) -> bool {
    if list.tracks.iter().any(|x| x.id == t.id) {
        return false;
    }
    list.tracks.push(t);
    if list.tracks.len() > LIST_MAX {
        list.tracks.remove(0);
    }
    true
}

/// Sıranın devam kaydı: çalan parçayı merkezde tutup sınır kadarını sakla
pub fn resume_of(queue: &[Track], cur: usize, pos_ms: u64) -> Resume {
    let start = cur.saturating_sub(RESUME_MAX / 2);
    let end = (start + RESUME_MAX).min(queue.len());
    Resume {
        queue: queue[start..end].to_vec(),
        cur: cur - start,
        pos_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u64) -> Track {
        serde_json::from_str(&format!(r#"{{"id":{id},"title":"p{id}"}}"#)).unwrap()
    }

    fn list(id: u64, name: &str, tracks: &[u64]) -> LocalList {
        LocalList {
            id,
            name: name.into(),
            tracks: tracks.iter().map(|i| t(*i)).collect(),
            ..LocalList::default()
        }
    }

    #[test]
    fn moving_items_like_drag_and_drop() {
        let run = |from, to| {
            let mut v = vec!['a', 'b', 'c', 'd'];
            let at = move_item(&mut v, from, to);
            (v.iter().collect::<String>(), at)
        };
        assert_eq!(run(0, 4), ("bcda".into(), 3)); // en sona
        assert_eq!(run(3, 0), ("dabc".into(), 0)); // en başa
        assert_eq!(run(1, 3), ("acbd".into(), 2));
        assert_eq!(run(1, 1), ("abcd".into(), 1)); // kendi yerine
        assert_eq!(run(1, 2), ("abcd".into(), 1));
        assert_eq!(run(9, 0), ("abcd".into(), 9)); // geçersiz
    }

    #[test]
    fn backup_merges_without_losing_anything() {
        let b = Backup {
            rustcloud_backup: 1,
            lists: vec![list(1, "Yol", &[1, 2, 3]), list(2, "Yeni", &[9])],
            likes: vec![t(5), t(6)],
            follows: vec![Artist {
                id: 7,
                name: "x".into(),
                ..Default::default()
            }],
            blocked: vec![40],
            notes: Vec::new(),
        };
        let text = serde_json::to_string(&b).unwrap();
        let mut lists = vec![list(1, "Yol", &[3, 4]), list(5, "Bende olan", &[8])];
        let (mut likes, mut follows, mut blocked) = (vec![t(5)], Vec::new(), HashSet::from([41]));
        let got = Backup::parse(&text)
            .unwrap()
            .merge(&mut lists, &mut likes, &mut follows, &mut blocked);
        assert_eq!(got, (1, 4, 1)); // 1 yeni liste; 1, 2, 9 ve 6 numaralı parçalar; 1 sanatçı
        assert_eq!(lists.len(), 3);
        assert_eq!(lists[2].id, 6); // kimlik çakışmaz
        assert_eq!(
            lists[0].tracks.iter().map(|t| t.id).collect::<Vec<_>>(),
            vec![3, 4, 1, 2]
        );
        assert_eq!((likes.len(), follows.len(), blocked.len()), (2, 1, 2));
        // başka bir JSON yedek sanılmaz
        assert!(Backup::parse(r#"{"lists":[]}"#).is_none());
        assert!(Backup::parse("merhaba").is_none());
    }

    #[test]
    fn old_playlist_file_still_loads() {
        // v0.9 biçimi: "offline" alanı yok
        let v: Vec<LocalList> =
            serde_json::from_str(r#"[{"id":3,"name":"Eski","tracks":[{"id":1,"title":"a"}]}]"#).unwrap();
        assert_eq!((v[0].id, v[0].tracks.len(), v[0].offline), (3, 1, false));
        assert_eq!(next_id(&v), 4);
        assert_eq!(next_id(&[]), 1);
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(safe_name("Yaz / Kış: 2026?"), "Yaz Kış 2026");
        assert_eq!(safe_name("..\\..\\x"), "x");
        assert_eq!(safe_name("???"), "liste");
    }
}
