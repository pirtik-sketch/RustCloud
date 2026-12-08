//! Rust, history.rs, yerel dinleme geçmişi — son 60 parça, history.json (yalnızca bu bilgisayarda)

use crate::sc::Track;

pub const MAX: usize = 60;

fn path() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("history.json"))
}

pub fn load() -> Vec<Track> {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Vec<Track>>(&t).ok())
        .unwrap_or_default()
}

pub fn save(list: &[Track]) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(body) = serde_json::to_string(list) {
        let _ = std::fs::write(p, body);
    }
}

/// Parçayı başa al (tekrarı kaldırır), sınırı uygula
pub fn push(list: &mut Vec<Track>, t: Track) {
    list.retain(|x| x.id != t.id);
    list.insert(0, t);
    list.truncate(MAX);
}
