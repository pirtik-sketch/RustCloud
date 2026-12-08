//! Rust, session.rs, oturum anahtarının yerel saklanması — Windows: %APPDATA%\dalga, diğer: ~/.config/dalga

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
struct Stored {
    oauth_token: String,
}

fn dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("dalga"))
}

fn file() -> Option<PathBuf> {
    dir().map(|d| d.join("session.json"))
}

pub fn load() -> Option<String> {
    let text = std::fs::read_to_string(file()?).ok()?;
    let stored: Stored = serde_json::from_str(&text).ok()?;
    Some(stored.oauth_token)
}

pub fn save(token: &str) -> Result<(), String> {
    let dir = dir().ok_or("ayar klasörü bulunamadı")?;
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
    if let Some(path) = file() {
        let _ = std::fs::remove_file(path);
    }
}
