//! Rust, local.rs, yerel çalma listeleri ve "kaldığın yerden devam" kaydı — yalnızca bu bilgisayarda,
//! playlists.json ve resume.json (SoundCloud yazma isteklerini engellediği için listeler yerelde tutulur)

use crate::sc::Track;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

/// Bir yerel listede en fazla bu kadar parça
pub const LIST_MAX: usize = 2000;
/// Devam kaydında saklanan en fazla sıra uzunluğu
pub const RESUME_MAX: usize = 300;

#[derive(Clone, Serialize, Deserialize)]
pub struct LocalList {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

impl LocalList {
    pub fn art_url(&self) -> Option<String> {
        self.tracks.iter().find_map(|t| t.art_url("t300x300"))
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Resume {
    pub queue: Vec<Track>,
    pub cur: usize,
    pub pos_ms: u64,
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
    load_json("playlists.json")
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
