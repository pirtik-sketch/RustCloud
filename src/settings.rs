//! Rust, settings.rs, kalıcı ayarlar (dil, Discord, ses) — oturum dosyasıyla aynı klasörde settings.json

use crate::i18n::LangPref;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Stored {
    #[serde(default = "default_lang")]
    lang: String,
    #[serde(default = "default_true")]
    discord: bool,
    #[serde(default = "default_volume")]
    volume: f32,
}

fn default_lang() -> String {
    "system".into()
}
fn default_true() -> bool {
    true
}
fn default_volume() -> f32 {
    0.8
}

pub struct Settings {
    pub lang: LangPref,
    pub discord: bool,
    pub volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: LangPref::System,
            discord: true,
            volume: default_volume(),
        }
    }
}

fn path() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("settings.json"))
}

pub fn load() -> Settings {
    let Some(text) = path().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Settings::default();
    };
    match serde_json::from_str::<Stored>(&text) {
        Ok(s) => Settings {
            lang: LangPref::from_key(&s.lang),
            discord: s.discord,
            volume: if s.volume.is_finite() {
                s.volume.clamp(0.0, 1.0)
            } else {
                default_volume()
            },
        },
        Err(_) => Settings::default(),
    }
}

pub fn save(s: &Settings) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let stored = Stored {
        lang: s.lang.key().to_owned(),
        discord: s.discord,
        volume: s.volume,
    };
    if let Ok(body) = serde_json::to_string_pretty(&stored) {
        let _ = std::fs::write(p, body);
    }
}
