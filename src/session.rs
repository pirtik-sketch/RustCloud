//! Rust, session.rs, oturum anahtarının yerel saklanması — Windows: %APPDATA%\rustcloud, diğer: ~/.config/rustcloud

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
struct Stored {
    oauth_token: String,
}

fn base() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base
}

pub fn config_dir() -> Option<PathBuf> {
    base().map(|b| b.join("rustcloud"))
}

/// Uygulamanın eski adı "dalga" iken kullanılan konum
fn legacy_file() -> Option<PathBuf> {
    base().map(|b| b.join("dalga").join("session.json"))
}

fn file() -> Option<PathBuf> {
    config_dir().map(|d| d.join("session.json"))
}

pub fn load() -> Option<String> {
    if let Some(token) = file().and_then(|f| read(&f)) {
        return Some(token);
    }
    // eski sürümden geçiş: oturumu yeni klasöre taşı
    let legacy = legacy_file()?;
    let token = read(&legacy)?;
    if save(&token).is_ok() {
        let _ = std::fs::remove_file(&legacy);
        if let Some(dir) = legacy.parent() {
            let _ = std::fs::remove_dir(dir); // boşsa silinir
        }
    }
    Some(token)
}

fn read(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let stored: Stored = serde_json::from_str(&text).ok()?;
    Some(stored.oauth_token)
}

pub fn save(token: &str) -> Result<(), String> {
    let dir = config_dir().ok_or("ayar klasörü bulunamadı")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("session.json");
    let body = serde_json::to_string(&Stored {
        oauth_token: token.to_owned(),
    })
    .map_err(|e| e.to_string())?;
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn clear() {
    for path in [file(), legacy_file()].into_iter().flatten() {
        let _ = std::fs::remove_file(path);
    }
}
