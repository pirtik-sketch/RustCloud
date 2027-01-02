//! Rust, settings.rs, kalıcı ayarlar — oturum dosyasıyla aynı klasörde settings.json

use crate::alarm::Alarm;
use crate::ambience;
use crate::eq::EqConfig;
use crate::headphones::Phones;
use crate::i18n::LangPref;
use crate::phone::Keys;
use crate::themes::{self, MyTheme};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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

/// Uygulama açılınca gösterilecek sayfa
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartPage {
    Home,
    Feed,
    Library,
    Likes,
    Lists,
}

/// "Şimdi çalıyor" ekranının görünümü
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NowLook {
    #[default]
    Cover,
    /// dönen plak
    Record,
    /// kapak bütün pencerede
    Poster,
    /// yalnızca sözler
    Lyrics,
}

/// Şarkının üstüne gelince en güzel yeri ne zaman dinletilsin
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PeekMode {
    Off,
    /// Alt basılıyken
    Alt,
    /// üstünde biraz durunca
    Hover,
}

/// Kullanıcının kendi ekolayzer ayarı
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EqPreset {
    pub name: String,
    pub preamp_db: f32,
    pub gains_db: [f32; 10],
}

/// Bir ses çıkışına (kulaklık, hoparlör…) özel ekolayzer
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceEq {
    pub device: String,
    pub eq: EqConfig,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(with = "lang_serde")]
    pub lang: LangPref,
    pub discord: bool,
    pub volume: f32,
    pub theme: ThemePref,
    /// vurgu rengi; 0 = temanın kendi rengi
    pub accent: u32,
    pub art_color: bool,
    pub compact: bool,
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
    /// otomatik DJ: vuruşları eşleyerek geçiş
    pub auto_dj: bool,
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
    /// sol/sağ dengesi, -1..1
    pub balance: f32,
    pub pan8d: bool,
    pub pan8d_rate: f32,
    /// üst çubukta YouTube Music seçili
    pub tube: bool,
    /// YouTube kısmının kenar çubuğu dar
    pub tube_slim: bool,
    /// Last.fm: kullanıcının kendi API anahtarı/gizli anahtarı ve oturumu
    pub lastfm_key: String,
    pub lastfm_secret: String,
    pub lastfm_session: String,
    pub lastfm_user: String,
    pub lastfm_on: bool,
    /// parçaların ses seviyesini eşitle
    pub normalize: bool,
    /// parça sonundaki sessizliği atla
    pub skip_silence: bool,
    /// ton kaydırma, yarım ton (tempo değişmez)
    pub pitch: f32,
    /// vokal kısma, 0..1
    pub vocal_cut: f32,
    /// ses çıkış cihazının adı; boş = sistem varsayılanı
    pub output_device: String,
    /// kısayolla (Ctrl+O) aralarında gezilecek çıkışlar; boş = hepsi
    pub outputs: Vec<String>,
    /// en güzel yerini dinle
    pub peek: PeekMode,
    pub now_look: NowLook,
    /// telefondan kumanda, parti modu, yayın kartı
    pub phone: bool,
    pub party: bool,
    pub card: bool,
    pub phone_keys: Keys,
    /// yayın kartının görünümü (1 kart, 2 şerit, 3 yalnız yazı) ve müzik durunca gizlenmesi
    pub card_look: u8,
    pub card_hide: bool,
    /// bilmecede kaç soru sorulsun; 0 = sonsuz
    pub quiz_rounds: u32,
    /// şarkı bilmecede on soruda en yüksek puan ve en uzun seri
    pub quiz_best: u32,
    pub quiz_streak: u32,
    /// aynısı sözü tamamlada
    pub line_best: u32,
    pub line_streak: u32,
    /// daha uzun oyunların rekorları: soru sayısı → puan
    pub quiz_long: BTreeMap<u32, u32>,
    pub line_long: BTreeMap<u32, u32>,
    /// mini oynatıcının derisi: boş kendi görünümü, "own" bizim derimiz, yoksa skins klasöründeki dosya
    pub skin: String,
    /// kaç kat büyük; altında ekolayzer ve sıra görünsün; sıranın fazladan satırları (29 piksellik)
    pub skin_size: u8,
    pub skin_eq: bool,
    pub skin_list: bool,
    pub skin_rows: u8,
    /// küçük ekranında: 0 çubuklar, 1 dalga, 2 boş
    pub skin_vis: u8,
    /// "bu çalan ne": mikrofondan dinle
    pub ears_mic: bool,
    /// odak turları
    pub focus: crate::focus::Plan,
    /// uyku zamanlayıcısı: müziğin kısıldığı ve sonrasında ortam sesinin sürdüğü dakikalar, başlayınca ekran kararsın
    pub sleep_fade: u32,
    pub sleep_air: u32,
    pub sleep_dark: bool,
    /// bu kadar dakika boşta kalınca sahne açılır (0 = kapalı); manzarası (boş: temanınki), kaç kez görüldü
    pub idle_scene: u32,
    pub idle_look: String,
    pub idle_seen: u32,
    /// yeni rozet kazanınca haber ver
    pub badges: bool,
    /// biri konuşunca müziği kıs (duck.rs): açık mı, bütün uygulamalar mı, duraklatsın mı, kalan ses
    pub duck: bool,
    pub duck_all: bool,
    pub duck_pause: bool,
    pub duck_to: f32,
    /// kaydırarak keşfette bölüm bitince sıradaki karta geçsin
    pub swipe_auto: bool,
    /// ana sayfada keşfet satırı
    pub home_fun: bool,
    pub eq_user: Vec<EqPreset>,
    /// her ses çıkışı kendi ekolayzerini hatırlasın
    pub eq_per_device: bool,
    pub eq_devices: Vec<DeviceEq>,
    /// ses çıkışlarına takılı kulaklıklar ve düzeltmeleri
    pub phones: Vec<Phones>,
    /// tema adı (themes.rs) ya da "my:<kimlik>"
    pub look: String,
    pub my_themes: Vec<MyTheme>,
    /// arkada kapak yokken temanın ışıkları
    pub glow: bool,
    /// arka planda çalan parçanın bulanık kapağı
    pub ambient: bool,
    /// arka plan yavaşça süzülsün, müzikle nefes alsın
    pub ambient_motion: bool,
    /// arkadaki manzara (scene): boş = temanınki, "off" = yok
    pub scene: String,
    /// müziğin altındaki ortam seslerinin düzeyleri (ambience::Air sırasıyla), 0..1
    pub air: Vec<f32>,
    pub air_on: bool,
    /// ortam sesleri müzik dururken de sürsün
    pub air_alone: bool,
    /// kulaklık çıkınca duraklat
    pub pause_unplugged: bool,
    /// uygulamada çalınamayan parçanın açık yüklemesini kendiliğinden bul
    pub auto_other: bool,
    /// müzikle uyan
    pub alarm: Alarm,
    /// yılbaşı gecesi sürprizi ve kutlaması görülen son yıl
    pub new_year: bool,
    pub new_year_seen: i64,
    /// "neler yeni" en son hangi sürüm için görüldü; boş = hiç
    pub seen_news: String,
    /// vurgu rengi çalan kapaktan alınsın
    pub accent_art: bool,
    /// vurgu rengi Windows'unki olsun
    pub accent_system: bool,
    /// seçilen yazı tipinin dosyası; boş = sistemin
    pub font: String,
    /// arayüz büyüklüğü (1 = %100)
    pub zoom: f32,
    pub start_page: StartPage,
    /// "+" düğmesinin eklediği liste
    pub quick_list: Option<u64>,
    /// karıştırırken benzer parçalar da araya girsin
    pub smart_shuffle: bool,
    pub hide_explicit: bool,
    /// uzun kayıtlarda kalınan yerden sürdür
    pub keep_places: bool,
    /// alt çubuğun üstünden akan zamanlı yorumlar
    pub flow_comments: bool,
    /// özeti açılan son yıl (ana sayfadaki hatırlatma için)
    pub recap_seen: i64,
    /// parça değişince bildirim (pencere arkadayken) ve takip edilenlerin yeni parçaları
    pub notify_track: bool,
    pub notify_news: bool,
    /// köşe hapının duruş noktası (pill.rs) ve sözleri
    pub pill_at: u8,
    pub pill_lyrics: bool,
    /// karaokede vokalin ne kadarı kısılsın, 0..1
    pub karaoke_cut: f32,
    /// söz yazısı boyutu, punto
    pub lyrics_size: f32,
    /// yabancı harfli sözlerin altında okunuşu
    pub lyrics_reading: bool,
    /// sözlerin altında arayüz diline çevirisi
    pub lyrics_translate: bool,
    pub listenbrainz_token: String,
    pub listenbrainz_user: String,
    pub listenbrainz_on: bool,
    /// her yerden çalışan kısayollar (Windows) ve hangi tuş takımıyla (winext::HOTKEY_BASES)
    pub hotkeys: bool,
    pub hotkey_base: usize,
    /// çalarken ekran kapanmasın (Windows)
    pub keep_awake: bool,
    /// vekil sunucu adresi (http://… ya da socks5://…)
    pub proxy: String,
    /// birlikte dinlerken görünen ad
    pub jam_name: String,
    pub jam_guests_add: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: LangPref::System,
            discord: true,
            volume: 0.8,
            theme: ThemePref::System,
            accent: 0,
            art_color: true,
            compact: false,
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
            auto_dj: false,
            speed: 1.0,
            cache_tracks: 20,
            keep_pitch: false,
            reverb: 0.0,
            room: 0.6,
            balance: 0.0,
            pan8d: false,
            pan8d_rate: 0.12,
            tube: false,
            tube_slim: false,
            lastfm_key: String::new(),
            lastfm_secret: String::new(),
            lastfm_session: String::new(),
            lastfm_user: String::new(),
            lastfm_on: true,
            normalize: false,
            skip_silence: false,
            pitch: 0.0,
            vocal_cut: 0.0,
            output_device: String::new(),
            outputs: Vec::new(),
            peek: PeekMode::Alt,
            now_look: NowLook::Cover,
            phone: false,
            party: false,
            card: false,
            phone_keys: Keys::default(),
            card_look: 1,
            card_hide: true,
            quiz_rounds: 20,
            quiz_best: 0,
            quiz_streak: 0,
            line_best: 0,
            line_streak: 0,
            quiz_long: BTreeMap::new(),
            line_long: BTreeMap::new(),
            skin: String::new(),
            skin_size: 2,
            skin_eq: false,
            skin_list: true,
            skin_rows: 0,
            skin_vis: 0,
            ears_mic: false,
            focus: crate::focus::Plan::default(),
            sleep_fade: 5,
            sleep_air: 0,
            sleep_dark: true,
            idle_scene: 5,
            idle_look: String::new(),
            idle_seen: 0,
            badges: true,
            duck: false,
            duck_all: false,
            duck_pause: false,
            duck_to: 0.25,
            swipe_auto: true,
            home_fun: true,
            eq_user: Vec::new(),
            eq_per_device: false,
            eq_devices: Vec::new(),
            phones: Vec::new(),
            look: themes::DEFAULT.into(),
            my_themes: Vec::new(),
            glow: true,
            ambient: true,
            ambient_motion: true,
            scene: String::new(),
            air: vec![0.0; ambience::COUNT],
            air_on: true,
            air_alone: false,
            pause_unplugged: true,
            auto_other: true,
            alarm: Alarm::default(),
            new_year: true,
            new_year_seen: 0,
            seen_news: String::new(),
            accent_art: false,
            accent_system: false,
            font: String::new(),
            zoom: 1.0,
            start_page: StartPage::Home,
            quick_list: None,
            smart_shuffle: false,
            hide_explicit: false,
            keep_places: true,
            flow_comments: true,
            recap_seen: 0,
            notify_track: true,
            notify_news: true,
            pill_at: 5,
            pill_lyrics: true,
            karaoke_cut: 1.0,
            lyrics_size: 26.0,
            lyrics_reading: true,
            lyrics_translate: false,
            listenbrainz_token: String::new(),
            listenbrainz_user: String::new(),
            listenbrainz_on: true,
            hotkeys: false,
            hotkey_base: 0,
            keep_awake: false,
            proxy: String::new(),
            jam_name: String::new(),
            jam_guests_add: true,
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

/// Daha önce kaydedilmiş ayar var mı (yoksa ilk açılış)
pub fn exists() -> bool {
    path().is_some_and(|p| p.exists())
}

pub fn load() -> Settings {
    let mut s = path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Settings>(&t).ok())
        .unwrap_or_default();
    s.sanitize();
    s
}

impl Settings {
    /// Bu çıkış için saklanan ekolayzer
    pub fn eq_of(&self, device: &str) -> Option<EqConfig> {
        self.eq_devices.iter().find(|d| d.device == device).map(|d| d.eq)
    }

    /// Ekolayzeri bu çıkışınki olarak sakla
    pub fn keep_eq(&mut self, device: &str, eq: EqConfig) {
        match self.eq_devices.iter_mut().find(|d| d.device == device) {
            Some(d) => d.eq = eq,
            None => self.eq_devices.push(DeviceEq {
                device: device.to_owned(),
                eq,
            }),
        }
    }

    /// Elle düzenlenmiş ya da bozuk değerleri güvenli aralığa çeker
    fn sanitize(&mut self) {
        let fix = |v: &mut f32, lo: f32, hi: f32, def: f32| {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { def };
        };
        fix(&mut self.volume, 0.0, 1.0, 0.8);
        fix(&mut self.speed, 0.5, 2.0, 1.0);
        fix(&mut self.reverb, 0.0, 1.0, 0.0);
        fix(&mut self.room, 0.0, 1.0, 0.6);
        fix(&mut self.pitch, -12.0, 12.0, 0.0);
        fix(&mut self.vocal_cut, 0.0, 1.0, 0.0);
        fix(&mut self.karaoke_cut, 0.0, 1.0, 1.0);
        fix(&mut self.zoom, 0.7, 2.0, 1.0);
        fix(&mut self.lyrics_size, 16.0, 48.0, 26.0);
        fix(&mut self.duck_to, 0.0, 0.8, 0.25);
        fix(&mut self.balance, -1.0, 1.0, 0.0);
        self.skin_size = self.skin_size.clamp(1, 4);
        self.skin_rows = self.skin_rows.min(14);
        if self.pan8d_rate <= 0.0 {
            self.pan8d_rate = 0.12;
        }
        fix(&mut self.pan8d_rate, 0.02, 1.0, 0.12);
        // yeni sesler eklenince ya da dosya elle bozulunca
        self.air.resize(ambience::COUNT, 0.0);
        for v in &mut self.air {
            fix(v, 0.0, 1.0, 0.0);
        }
        for g in self.phones.iter_mut().flat_map(|p| &mut p.gains) {
            fix(g, -12.0, 12.0, 0.0);
        }
        if self.quiz_rounds > 100 {
            self.quiz_rounds = 20;
        }
        self.alarm.sanitize();
        self.focus.sanitize();
        self.sleep_fade = self.sleep_fade.min(60);
        self.sleep_air = self.sleep_air.min(240);
        self.idle_scene = self.idle_scene.min(120);
        self.pill_at = self.pill_at.min(5);
        self.crossfade = self.crossfade.min(12);
        self.cache_tracks = self.cache_tracks.min(200);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_file_gets_new_defaults_and_bad_values_are_fixed() {
        // v0.9 ayar dosyası: yeni alanların hiçbiri yok, artık kullanılmayan bir alan var
        let mut s: Settings = serde_json::from_str(
            r#"{"lang":"tr","volume":7.0,"speed":1.25,"sidebar_art":true,"crossfade":99,"theme":"dark"}"#,
        )
        .unwrap();
        s.sanitize();
        assert_eq!((s.volume, s.speed, s.crossfade), (1.0, 1.25, 12));
        assert_eq!(s.lang, LangPref::Turkish);
        assert_eq!((s.look.as_str(), s.zoom, s.ambient), ("cloud", 1.0, true));
        s.zoom = f32::NAN;
        s.pan8d_rate = -4.0;
        s.air = vec![2.0, f32::NAN];
        s.sanitize();
        assert_eq!(s.air, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!((s.zoom, s.pan8d_rate), (1.0, 0.12));
    }

    #[test]
    fn round_trip() {
        let mut s = Settings {
            quick_list: Some(4),
            look: "wine".into(),
            start_page: StartPage::Lists,
            ..Settings::default()
        };
        s.eq_user.push(EqPreset {
            name: "Araba".into(),
            preamp_db: -2.0,
            gains_db: [1.0; 10],
        });
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), s);
    }
}
