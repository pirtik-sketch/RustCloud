//! Rust, settings.rs, kalıcı ayarlar — oturum dosyasıyla aynı klasörde settings.json

use crate::eq::EqConfig;
use crate::i18n::LangPref;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    System,
    Dark,
    Light,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarViz {
    Off,
    Spectrum,
    Wave,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Autostart {
    Off,
    Window,
    Tray,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(with = "lang_serde")]
    pub lang: LangPref,
    pub discord: bool,
    pub volume: f32,
    pub theme: ThemePref,
    pub accent: u32,
    pub art_color: bool,
    pub compact: bool,
    pub sidebar_art: bool,
    pub bar_viz: BarViz,
    pub autoplay: bool,
    pub keep_playing_on_close: bool,
    pub autostart: Autostart,
    pub media_keys: bool,
    pub mini_on_top: bool,
    pub eq: EqConfig,
    pub eq_preset: usize,
    pub auto_update: bool,
    pub shuffle: bool,
    pub repeat: u8,
    pub resume: bool,
    /// parçalar arası geçiş, saniye (0 = boşluksuz)
    pub crossfade: u32,
    /// çalma hızı (0.5–2.0)
    pub speed: f32,
    /// disk önbelleğinde tutulacak son parça sayısı (0 = kapalı)
    pub cache_tracks: u32,
    /// hız değişince ton korunsun (yalnızca tempo)
    pub keep_pitch: bool,
    /// yankı miktarı ve oda boyutu, 0..1
    pub reverb: f32,
    pub room: f32,
    /// 8D ses ve dönme hızı (tur/sn)
    pub pan8d: bool,
    pub pan8d_rate: f32,
    /// Last.fm: kullanıcının kendi API anahtarı/gizli anahtarı ve oturumu
    pub lastfm_key: String,
    pub lastfm_secret: String,
    pub lastfm_session: String,
    pub lastfm_user: String,
    pub lastfm_on: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: LangPref::System,
            discord: true,
            volume: 0.8,
            theme: ThemePref::System,
            accent: crate::theme::rgb_u32(crate::theme::ORANGE),
            art_color: true,
            compact: false,
            sidebar_art: true,
            bar_viz: BarViz::Off,
            autoplay: true,
            keep_playing_on_close: cfg!(windows),
            autostart: Autostart::Off,
            media_keys: true,
            mini_on_top: true,
            eq: EqConfig::default(),
            eq_preset: 0,
            auto_update: true,
            shuffle: false,
            repeat: 0,
            resume: true,
            crossfade: 0,
            speed: 1.0,
            cache_tracks: 20,
            keep_pitch: false,
            reverb: 0.0,
            room: 0.6,
            pan8d: false,
            pan8d_rate: 0.12,
            lastfm_key: String::new(),
            lastfm_secret: String::new(),
            lastfm_session: String::new(),
            lastfm_user: String::new(),
            lastfm_on: true,
        }
    }
}

mod lang_serde {
    use crate::i18n::LangPref;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &LangPref, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(v.key())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<LangPref, D::Error> {
        Ok(LangPref::from_key(&String::deserialize(d)?))
    }
}

fn path() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("settings.json"))
}

pub fn load() -> Settings {
    let mut s = path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Settings>(&t).ok())
        .unwrap_or_default();
    if !s.volume.is_finite() {
        s.volume = 0.8;
    }
    s.volume = s.volume.clamp(0.0, 1.0);
    if !s.speed.is_finite() {
        s.speed = 1.0;
    }
    s.speed = s.speed.clamp(0.5, 2.0);
    s.crossfade = s.crossfade.min(12);
    s.cache_tracks = s.cache_tracks.min(200);
    for v in [&mut s.reverb, &mut s.room] {
        if !v.is_finite() {
            *v = 0.0;
        }
        *v = v.clamp(0.0, 1.0);
    }
    if !s.pan8d_rate.is_finite() || s.pan8d_rate <= 0.0 {
        s.pan8d_rate = 0.12;
    }
    s.pan8d_rate = s.pan8d_rate.clamp(0.02, 1.0);
    s
}

pub fn save(s: &Settings) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(body) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(p, body);
    }
}
