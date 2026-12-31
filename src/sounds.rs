//! Rust, sounds.rs, şarkıya özel ses — seçilen parçalar kendi hızı, tonu, yankısı, 8D'si, vokal kısması ve
//! ekolayzeriyle çalar. Her birinin kendi Fx'i ve ekolayzeri vardır: geçişte eski parça eski, yenisi yeni sesiyle
//! sürer; önden çözülen sıradaki parça da baştan doğru sesle başlar. Kayıt: sounds.json.

use crate::audio::Fx;
use crate::eq::{EqConfig, EqShared};
use crate::sc::Track;
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Ses panelindeki ayarların tamamı
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub speed: f32,
    pub keep_pitch: bool,
    pub pitch: f32,
    pub vocal_cut: f32,
    pub reverb: f32,
    pub room: f32,
    pub pan8d: bool,
    pub pan8d_rate: f32,
    pub eq: EqConfig,
}

impl Default for Sound {
    fn default() -> Self {
        Self::of(&Settings::default())
    }
}

impl Sound {
    pub fn of(s: &Settings) -> Self {
        Self {
            speed: s.speed,
            keep_pitch: s.keep_pitch,
            pitch: s.pitch,
            vocal_cut: s.vocal_cut,
            reverb: s.reverb,
            room: s.room,
            pan8d: s.pan8d,
            pan8d_rate: s.pan8d_rate,
            eq: s.eq,
        }
    }

    pub fn put(&self, s: &mut Settings) {
        s.speed = self.speed;
        s.keep_pitch = self.keep_pitch;
        s.pitch = self.pitch;
        s.vocal_cut = self.vocal_cut;
        s.reverb = self.reverb;
        s.room = self.room;
        s.pan8d = self.pan8d;
        s.pan8d_rate = self.pan8d_rate;
        s.eq = self.eq;
    }

    fn apply(&self, l: &Live) {
        if self.keep_pitch {
            l.fx.set_tempo(self.speed);
            l.fx.set_pitch(self.pitch);
        } else {
            l.fx.set_record(self.speed, self.pitch);
        }
        l.fx.set_vocal(self.vocal_cut);
        l.fx.set_reverb(self.reverb, self.room);
        l.fx.set_pan8d(if self.pan8d { self.pan8d_rate } else { 0.0 });
        l.eq.set(self.eq);
    }

    /// "0,80x · yankı · ekolayzer" gibi kısa anlatım
    pub fn summary(&self) -> String {
        let mut v = Vec::new();
        if (self.speed - 1.0).abs() > 0.004 {
            v.push(format!("{:.2}x", self.speed));
        }
        if self.pitch != 0.0 {
            v.push(tf!("ton {:+.0}", "pitch {:+.0}", self.pitch));
        }
        if self.vocal_cut > 0.0 {
            v.push(t!("vokal kısık", "vocals down").into());
        }
        if self.reverb > 0.0 {
            v.push(t!("yankı", "reverb").into());
        }
        if self.pan8d {
            v.push("8D".into());
        }
        if self.eq.enabled {
            v.push(t!("ekolayzer", "equalizer").into());
        }
        if v.is_empty() {
            v.push(t!("düz ses", "plain sound").into());
        }
        v.join(" · ")
    }
}

/// Parçanın çalarken kullandığı ses; arayüz değiştirince çalan kaynak hemen duyar
pub struct Live {
    pub fx: Arc<Fx>,
    pub eq: Arc<EqShared>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub sound: Sound,
}

struct Book {
    /// en son değişen başta
    list: Vec<Saved>,
    live: HashMap<u64, Arc<Live>>,
    /// yeni `Live`ların ortakları (seviye eşitleme, kulaklık düzeltmesi)
    fx: Arc<Fx>,
    eq: Arc<EqShared>,
    /// birlikte dinlerken (bkz. app/ownsound.rs)
    off: bool,
}

static BOOK: OnceLock<Mutex<Book>> = OnceLock::new();

fn with<R>(f: impl FnOnce(&mut Book) -> R) -> Option<R> {
    BOOK.get().map(|b| f(&mut b.lock().unwrap()))
}

fn path() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("sounds.json"))
}

/// Açılışta bir kez
pub fn init(fx: Arc<Fx>, eq: Arc<EqShared>) {
    let list = path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let book = Book {
        list,
        live: HashMap::new(),
        fx,
        eq,
        off: false,
    };
    if let Err(b) = BOOK.set(Mutex::new(book)) {
        // yeniden kurulum (denemeler)
        if let Ok(b) = b.into_inner() {
            with(|x| *x = b);
        }
    }
}

pub fn set_off(off: bool) {
    with(|b| b.off = off);
}

pub fn of(id: u64) -> Option<Sound> {
    with(|b| {
        let own = b.list.iter().find(|s| s.id == id).filter(|_| !b.off);
        own.map(|s| s.sound)
    })
    .flatten()
}

/// Çalacak parçanın kendi sesi (yoksa herkesinki kullanılır)
pub fn live(id: u64) -> Option<Arc<Live>> {
    with(|b| {
        let sound = b.list.iter().find(|s| s.id == id).filter(|_| !b.off)?.sound;
        let (fx, eq) = (&b.fx, &b.eq);
        let l = b.live.entry(id).or_insert_with(|| {
            let l = Live {
                fx: fx.sibling(),
                eq: eq.sibling(sound.eq),
            };
            sound.apply(&l);
            Arc::new(l)
        });
        Some(l.clone())
    })
    .flatten()
}

/// Parçanın sesini kur ya da değiştir; çalıyorsa hemen duyulur. Diske `save` yazar.
pub fn set(t: &Track, sound: Sound) {
    with(|b| {
        match b.list.iter_mut().find(|s| s.id == t.id) {
            Some(s) => s.sound = sound,
            None => b.list.insert(
                0,
                Saved {
                    id: t.id,
                    title: t.title().to_owned(),
                    artist: t.artist().to_owned(),
                    sound,
                },
            ),
        }
        if let Some(l) = b.live.get(&t.id) {
            sound.apply(l);
        }
    });
}

pub fn forget(id: u64) {
    with(|b| {
        b.list.retain(|s| s.id != id);
        b.live.remove(&id);
    });
    save();
}

pub fn list() -> Vec<Saved> {
    with(|b| b.list.clone()).unwrap_or_default()
}

pub fn save() {
    let (Some(p), Some(text)) = (path(), with(|b| serde_json::to_string(&b.list).ok()).flatten()) else {
        return;
    };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_goes_in_and_out_of_settings() {
        let mut s = Settings {
            speed: 0.8,
            reverb: 0.4,
            pitch: -2.0,
            pan8d: true,
            ..Settings::default()
        };
        s.eq.enabled = true;
        let own = Sound::of(&s);
        assert!(own.summary().starts_with("0.80x"));
        let mut other = Settings::default();
        assert_ne!(Sound::of(&other), own);
        own.put(&mut other);
        assert_eq!(Sound::of(&other), own);
        // yarım kalmış kayıt varsayılanlarla tamamlanır
        let x: Saved = serde_json::from_str(r#"{"id":5,"sound":{"speed":1.25}}"#).unwrap();
        assert_eq!(
            (x.sound.speed, x.sound.room, x.sound.eq.enabled),
            (1.25, 0.6, false)
        );
    }
}
