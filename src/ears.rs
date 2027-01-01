//! Rust, ears.rs, "Bu çalan ne?" — başka bir uygulamada, videoda ya da odada çalan şarkıyı tanır. Birkaç saniye dinler
//! (capture.rs), parmak izini çıkarır (fingerprint.rs), Shazam'ın herkese açık olmayan tanıma adresine sorar, bulunanı
//! SoundCloud'da arar. Kendi thread'inde çalışır: pencere gizliyken kısayolla da olur, sonucu bildirimle söyler.

use crate::capture::{self, From, Tape};
use crate::fingerprint;
use crate::import;
use crate::notify::Notifier;
use crate::player::Player;
use crate::sc::{Sc, Track};
use crate::util::next_rand;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Dinlerken bu uzunluklarda sorulur: çoğu şarkı ilkinde bulunur
const ASK_AT: [f32; 3] = [4.5, 8.0, 12.0];
/// Bu kadar saniye hiç ses gelmezse vazgeçilir
const SILENCE: f32 = 7.0;
/// Bunun altı sessizliktir
const QUIET: f32 = 0.0015;
/// Hatırlanan en fazla şarkı
const KEPT: usize = 300;
/// SoundCloud'daki yükleme bundan az benzerse "bulundu" denmez
const LIKE: f32 = 0.55;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub year: String,
    pub cover: Option<String>,
}

/// Bulunan şarkı ve SoundCloud'daki karşılığı
#[derive(Clone, Serialize, Deserialize)]
pub struct Heard {
    pub song: Song,
    /// unix sn
    pub at: i64,
    #[serde(default)]
    pub track: Option<Track>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub enum Stage {
    #[default]
    Idle,
    /// kaç saniyedir; ses düzeyi 0..1
    Listening(f32),
    /// SoundCloud'da aranıyor
    Looking,
    /// listenin başındaki
    Found,
    /// tanınamadı
    Unknown,
    /// hiç ses gelmedi
    Silent,
    Failed(String),
}

#[derive(Default)]
pub struct State {
    pub stage: Stage,
    pub since: Option<Instant>,
    pub list: Vec<Heard>,
    /// kısayolla dinlerken mikrofon
    pub mic: bool,
    /// kısayolla başladı: pencere öndeyse sayfası açılsın
    pub show: bool,
    /// sonuç arayüzde görülüyor: bildirim gerekmez
    pub seen: bool,
    run: u64,
}

#[derive(Clone)]
pub struct Ears {
    state: Arc<Mutex<State>>,
    player: Player,
    notifier: Notifier,
    sc: Arc<Sc>,
}

fn file() -> Option<std::path::PathBuf> {
    crate::session::config_dir().map(|d| d.join("heard.json"))
}

fn save(list: &[Heard]) {
    if let (Some(p), Ok(text)) = (file(), serde_json::to_string(list)) {
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(p, text);
    }
}

/// Yanıttan şarkı; eşleşme yoksa None
pub fn song_of(v: &Value) -> Option<Song> {
    let t = v.get("track")?;
    let text = |v: &Value| v.as_str().map(str::trim).unwrap_or_default().to_owned();
    let (title, artist) = (text(&t["title"]), text(&t["subtitle"]));
    if title.is_empty() {
        return None;
    }
    let meta = |name: &str| {
        let sections = t["sections"].as_array()?;
        let rows = sections.iter().filter_map(|s| s["metadata"].as_array()).flatten();
        let row = rows.into_iter().find(|m| m["title"].as_str() == Some(name))?;
        Some(text(&row["text"]))
    };
    let images = &t["images"];
    Some(Song {
        title,
        artist,
        album: meta("Album").unwrap_or_default(),
        year: meta("Released").unwrap_or_default(),
        cover: [&images["coverart"], &images["background"]]
            .into_iter()
            .find_map(|v| v.as_str().map(str::to_owned)),
    })
}

/// Rastgele kimlik: 8-4-4-4-12
fn uuid(seed: &mut u64) -> String {
    let (a, b) = (next_rand(seed), next_rand(seed));
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        a >> 16 & 0xffff,
        a & 0xfff,
        0x8000 | b >> 48 & 0x3fff,
        b & 0xffff_ffff_ffff
    )
}

/// Parmak izini sor
fn recognise(print: &fingerprint::Print) -> Result<Option<Song>, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let ms = now.as_millis() as u64;
    let mut seed = now.as_nanos() as u64 | 1;
    let url = format!(
        "https://amp.shazam.com/discovery/v5/en/US/android/-/tag/{}/{}?sync=true&webv3=true&sampling=true\
         &connected=&shazamapiversion=v3&sharehub=true&video=v3",
        uuid(&mut seed).to_uppercase(),
        uuid(&mut seed)
    );
    let body = json!({
        "timezone": "Europe/Istanbul",
        "signature": { "uri": print.uri(), "samplems": print.millis(), "timestamp": ms },
        "timestamp": ms,
        "context": {},
        "geolocation": {}
    });
    let res = crate::net::builder()
        .user_agent("Dalvik/2.1.0 (Linux; U; Android 12; Pixel 6 Build/SD1A.210817.023)")
        .build()
        .post(&url)
        .set("Content-Language", "en_US")
        .set("Accept-Language", "en-US")
        .set("Content-Type", "application/json")
        .send_string(&body.to_string());
    match res {
        Ok(r) => {
            let text = r.into_string().map_err(|e| e.to_string())?;
            let v: Value = serde_json::from_str(&text).map_err(|_| {
                t!(
                    "Tanıma hizmeti anlaşılmaz bir yanıt verdi",
                    "The recognition service sent an odd answer"
                )
            })?;
            Ok(song_of(&v))
        }
        Err(ureq::Error::Status(429, _)) => Err(t!(
            "Çok sık soruldu; birkaç dakika sonra yeniden dene",
            "Asked too often; try again in a few minutes"
        )
        .into()),
        Err(ureq::Error::Status(c, _)) => Err(tf!(
            "Tanıma hizmeti yanıt vermiyor ({})",
            "The recognition service isn't answering ({})",
            c
        )),
        Err(_) => Err(t!("İnternete bağlanılamadı", "Couldn't connect to the internet").into()),
    }
}

impl Ears {
    pub fn new(player: Player, notifier: Notifier, sc: Arc<Sc>) -> Self {
        let read = |p| serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok();
        let state = State {
            list: file().and_then(read).unwrap_or_default(),
            ..State::default()
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            player,
            notifier,
            sc,
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn busy(&self) -> bool {
        matches!(self.lock().stage, Stage::Listening(_) | Stage::Looking)
    }

    pub fn cancel(&self) {
        let mut s = self.lock();
        s.run += 1;
        s.stage = Stage::Idle;
    }

    pub fn forget(&self, at: i64) {
        let mut s = self.lock();
        s.list.retain(|h| h.at != at);
        save(&s.list);
        if s.stage == Stage::Found {
            s.stage = Stage::Idle;
        }
    }

    /// Dinlemeye başla; dinliyorsa bırak
    pub fn listen(&self, from: From, wake: impl Fn() + Send + 'static) {
        if self.busy() {
            self.cancel();
            return wake();
        }
        let run = {
            let mut s = self.lock();
            s.run += 1;
            s.stage = Stage::Listening(0.0);
            s.since = Some(Instant::now());
            s.run
        };
        let me = self.clone();
        let _ = std::thread::Builder::new().name("ears".into()).spawn(move || {
            // kendi çalan müziğimiz karışmasın
            let st = me.player.status();
            let ours = st.active && !st.paused;
            if ours {
                me.player.pause();
                std::thread::sleep(Duration::from_millis(350));
            }
            let end = me.hear(from, run, &wake);
            if ours && me.player.status().paused {
                me.player.play();
            }
            // None: vazgeçildi
            if let Some(end) = end {
                me.tell(run, end);
            }
            wake();
        });
    }

    /// Kısayolla: pencereye bakılmıyorsa "dinliyorum" diye haber verir
    pub fn listen_from_afar(&self, wake: impl Fn() + Send + 'static) {
        let (from, tell) = {
            let mut s = self.lock();
            s.show = true;
            (if s.mic { From::Mic } else { From::Speakers }, !s.seen)
        };
        if tell && !self.busy() {
            let text = t!("Birkaç saniye sürer", "This takes a few seconds");
            self.notifier.heard(t!("Dinliyorum…", "Listening…"), text, None);
        }
        self.listen(from, wake);
    }

    /// Sonucu yaz; sayfasına bakılmıyorsa bildirim göster
    fn tell(&self, run: u64, end: Stage) {
        let (title, body, track) = {
            let mut s = self.lock();
            if s.run != run {
                return;
            }
            s.stage = end;
            if s.seen {
                return;
            }
            let later = t!(
                "Biraz daha ilerisinde yeniden dene",
                "Try again a little later in the song"
            );
            match (&s.stage, s.list.first()) {
                (Stage::Found, Some(h)) => (h.song.title.clone(), h.song.artist.clone(), h.track.clone()),
                (Stage::Silent, _) => (
                    t!("Ses duymuyorum", "I can't hear anything").to_owned(),
                    t!(
                        "Şarkı çalarken yeniden dene",
                        "Try again while the song is playing"
                    )
                    .to_owned(),
                    None,
                ),
                (Stage::Failed(e), _) => (
                    t!("Şarkı tanınamadı", "Couldn't name the song").to_owned(),
                    e.clone(),
                    None,
                ),
                _ => (
                    t!("Bunu tanıyamadım", "I don't know this one").to_owned(),
                    later.to_owned(),
                    None,
                ),
            }
        };
        self.notifier.heard(&title, &body, track.as_ref());
    }

    /// Bu dinleme sürüyorsa durumu değiştir
    fn stage(&self, run: u64, to: Stage) -> bool {
        let mut s = self.lock();
        let mine = s.run == run;
        if mine {
            s.stage = to;
        }
        mine
    }

    fn hear(&self, from: From, run: u64, wake: &dyn Fn()) -> Option<Stage> {
        let (tape, stop) = (Mutex::new(Tape::default()), AtomicBool::new(false));
        std::thread::scope(|s| {
            let recorder = s.spawn(|| capture::record(from, &tape, &stop));
            let end = self.ask_along(&tape, run, wake, &|| recorder.is_finished());
            stop.store(true, Relaxed);
            match (end, recorder.join()) {
                (None, _) => None,
                (Some(Stage::Silent), Ok(Err(e))) => Some(Stage::Failed(e)),
                (end, _) => end,
            }
        })
    }

    /// Dinleme sürerken ara ara sor. `over`: kayıt bitti (aygıt kapandı)
    fn ask_along(
        &self,
        tape: &Mutex<Tape>,
        run: u64,
        wake: &dyn Fn(),
        over: &dyn Fn() -> bool,
    ) -> Option<Stage> {
        let began = Instant::now();
        let mut next = 0;
        let mut loud = false;
        let mut failed = None;
        loop {
            std::thread::sleep(Duration::from_millis(80));
            let (secs, level) = {
                let t = tape.lock().unwrap();
                let rate = t.rate.max(1) as usize;
                let tail = &t.pcm[t.pcm.len().saturating_sub(rate / 8)..];
                let peak = tail.iter().fold(0.0f32, |a, b| a.max(b.abs()));
                (t.pcm.len() as f32 / rate as f32, peak)
            };
            if !self.stage(run, Stage::Listening((level * 1.6).min(1.0))) {
                return None;
            }
            wake();
            loud |= level > QUIET;
            let waited = began.elapsed().as_secs_f32();
            // hoparlöre ses gitmezken yeni örnek de gelmez
            let stuck = over() || waited > ASK_AT[ASK_AT.len() - 1] + 6.0;
            if !loud {
                match stuck || waited > SILENCE {
                    true => return Some(Stage::Silent),
                    false => continue,
                }
            }
            if secs < ASK_AT[next] && !stuck {
                continue;
            }
            let pcm = {
                let t = tape.lock().unwrap();
                fingerprint::to_16k(&t.pcm, t.rate)
            };
            let print = fingerprint::of(&pcm);
            if print.peaks() > 0 {
                match recognise(&print) {
                    Ok(Some(song)) => {
                        let go = self.stage(run, Stage::Looking);
                        wake();
                        return go.then(|| self.keep(song));
                    }
                    Ok(None) => failed = None,
                    Err(e) => failed = Some(e),
                }
            }
            next += 1;
            if next >= ASK_AT.len() || stuck {
                return Some(failed.map_or(Stage::Unknown, Stage::Failed));
            }
        }
    }

    /// Bulunanı SoundCloud'daki yüklemesiyle birlikte listeye koy
    fn keep(&self, song: Song) -> Stage {
        let want = import::Item {
            artist: song.artist.clone(),
            title: song.title.clone(),
            ms: 0,
        };
        let best = |list: Vec<Track>| {
            let good = list.into_iter().filter(|t| t.is_playable() && !t.is_preview());
            let scored = good.map(|t| (import::score(&want, &t), t));
            scored.max_by(|a, b| a.0.total_cmp(&b.0)).filter(|b| b.0 >= LIKE)
        };
        let found = self.sc.search(&want.query(), 0).ok().and_then(best);
        let mut s = self.lock();
        s.list
            .retain(|h| (&h.song.title, &h.song.artist) != (&song.title, &song.artist));
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let heard = Heard {
            song,
            at: at.as_secs() as i64,
            track: found.map(|f| f.1),
        };
        s.list.insert(0, heard);
        s.list.truncate(KEPT);
        save(&s.list);
        Stage::Found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read_defensively() {
        let v = json!({
            "matches": [{ "id": "1" }],
            "track": {
                "title": " Gece Treni ", "subtitle": "Defne Kara",
                "images": { "background": "https://b", "coverart": "https://c" },
                "sections": [
                    { "type": "LYRICS" },
                    { "metadata": [{ "title": "Album", "text": "Raylar" }, { "title": "Released", "text": "2019" }] }
                ]
            }
        });
        let s = song_of(&v).unwrap();
        assert_eq!(
            (s.title.as_str(), s.artist.as_str()),
            ("Gece Treni", "Defne Kara")
        );
        assert_eq!((s.album.as_str(), s.year.as_str()), ("Raylar", "2019"));
        assert_eq!(s.cover.as_deref(), Some("https://c"));
        assert!(song_of(&json!({ "matches": [], "retryms": 3000 })).is_none());
        assert!(song_of(&json!({ "track": { "title": "" } })).is_none());
        let bare = song_of(&json!({ "track": { "title": "X" } })).unwrap();
        assert!(bare.cover.is_none() && bare.album.is_empty());
    }

    #[test]
    fn identifiers_look_right() {
        let mut seed = 42;
        let (a, b) = (uuid(&mut seed), uuid(&mut seed));
        assert_ne!(a, b);
        let parts: Vec<usize> = a.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
        assert_eq!(a.as_bytes()[14], b'4');
    }
}
