//! Rust, duck.rs, biri konuşunca müziği kısma — Windows'ta öteki uygulamaların o anki ses düzeyine bakılır; Discord gibi
//! bir sohbetten (istenirse bütün uygulamalardan) ses gelince müzik yumuşakça kısılır ya da duraklar, susunca geri
//! gelir. Kayıt yapılmaz: yalnızca düzeyi okunur. Ayrı thread'de döner, pencere gizliyken de çalışır.

use crate::gate;
use crate::player::Player;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Bu düzeyin altı fısıltı ya da gürültü sayılır
const LOUD: f32 = 0.018;
/// Konuşma sayılması ve bitmesi için
const START_VOICE: Duration = Duration::from_millis(90);
const HOLD_VOICE: Duration = Duration::from_millis(1400);
/// Bütün uygulamalar dinlenirken: kısa bildirim seslerinde kısılmasın
const START_ALL: Duration = Duration::from_millis(900);
const HOLD_ALL: Duration = Duration::from_millis(2200);

/// Sesli sohbet uygulamaları (exe adı, görünen ad)
const VOICE: &[(&str, &str)] = &[
    ("discord", "Discord"),
    ("vesktop", "Discord"),
    ("ms-teams", "Teams"),
    ("teams", "Teams"),
    ("zoom", "Zoom"),
    ("skype", "Skype"),
    ("slack", "Slack"),
    ("telegram", "Telegram"),
    ("whatsapp", "WhatsApp"),
    ("signal", "Signal"),
    ("viber", "Viber"),
    ("ts3client", "TeamSpeak"),
    ("teamspeak", "TeamSpeak"),
    ("mumble", "Mumble"),
    ("ciscocollabhost", "Webex"),
    ("webex", "Webex"),
    ("element", "Element"),
    ("guilded", "Guilded"),
];

/// Bu bilgisayarda yapılabiliyor mu
pub const SUPPORTED: bool = cfg!(windows);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    /// yalnızca sohbet uygulamaları değil, hepsi
    pub all: bool,
    /// kısmak yerine duraklat
    pub pause: bool,
    /// kısılınca kalan ses, 0..1
    pub to: f32,
}

/// Sohbet uygulamasıysa görünen adı
pub fn voice_app(exe: &str) -> Option<&'static str> {
    let exe = exe.to_lowercase();
    let exe = exe.strip_suffix(".exe").unwrap_or(&exe);
    VOICE
        .iter()
        .find(|(n, _)| {
            exe.strip_prefix(n).is_some_and(|rest| {
                !rest.starts_with(char::is_alphabetic)
                    || rest.starts_with("ptb")
                    || rest.starts_with("canary")
                    || rest.starts_with("desktop")
            })
        })
        .map(|x| x.1)
}

/// Düzeylerden "konuşuyor mu"
#[derive(Default)]
pub struct Ear {
    since: Option<Instant>,
    last: Option<Instant>,
    on: bool,
}

impl Ear {
    pub fn hear(&mut self, peak: f32, now: Instant, all: bool) -> bool {
        let (start, hold) = match all {
            true => (START_ALL, HOLD_ALL),
            false => (START_VOICE, HOLD_VOICE),
        };
        if peak > LOUD {
            self.last = Some(now);
        }
        // heceler arasındaki kısa boşluklar konuşmayı bölmez
        let quiet = self.last.map_or(Duration::MAX, |t| now - t);
        if quiet > Duration::from_millis(350) {
            self.since = None;
        } else if self.since.is_none() {
            self.since = Some(now);
        }
        if self.on {
            self.on = quiet < hold;
        } else {
            self.on = self.since.is_some_and(|t| now - t >= start);
        }
        self.on
    }
}

/// Bırakılınca durur ve müziği eski düzeyine getirir
pub struct Ducker {
    stop: Arc<AtomicBool>,
    who: Arc<Mutex<Option<String>>>,
    pub config: Config,
}

impl Ducker {
    pub fn start(player: Player, config: Config, wake: impl Fn() + Send + 'static) -> Self {
        let (stop, who) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        let (s, w) = (stop.clone(), who.clone());
        let _ = std::thread::Builder::new()
            .name("duck".into())
            .spawn(move || run(&player, config, &s, &w, &wake));
        Self { stop, who, config }
    }

    /// Kısan uygulamanın adı
    pub fn talking(&self) -> Option<String> {
        self.who.lock().ok()?.clone()
    }
}

impl Drop for Ducker {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        gate::duck(1.0);
    }
}

fn run(player: &Player, c: Config, stop: &AtomicBool, who: &Mutex<Option<String>>, wake: &dyn Fn()) {
    let mut levels = Levels::new(c.all);
    let mut ear = Ear::default();
    let mut was = false;
    // duraklatan bizsek sürdüren de biz oluruz; arada kullanıcı başlattıysa karışmayız
    let mut ours = false;
    while !stop.load(Relaxed) {
        let st = player.status();
        let playing = st.active && !st.paused;
        // müzik çalmıyorken bakmaya gerek yok
        if !playing && !was && !ours {
            std::thread::sleep(Duration::from_millis(400));
            continue;
        }
        let (name, peak) = levels.loudest();
        let on = ear.hear(peak, Instant::now(), c.all);
        if on != was {
            was = on;
            if let Ok(mut w) = who.lock() {
                *w = on.then_some(name);
            }
            match (on, c.pause) {
                (true, true) if playing => {
                    ours = true;
                    player.pause();
                }
                (true, false) => gate::duck(c.to),
                (false, _) => {
                    gate::duck(1.0);
                    if std::mem::take(&mut ours) && !playing {
                        player.play();
                    }
                }
                _ => {}
            }
            wake();
        } else if ours && playing {
            ours = false;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    if ours && player.status().paused {
        player.play();
    }
    gate::duck(1.0);
}

#[cfg(not(windows))]
struct Levels;

#[cfg(not(windows))]
impl Levels {
    fn new(_all: bool) -> Self {
        Self
    }
    /// En yüksek düzeydeki uygulama
    fn loudest(&mut self) -> (String, f32) {
        (String::new(), 0.0)
    }
}

#[cfg(windows)]
use win::Levels;

#[cfg(windows)]
mod win {
    use super::voice_app;
    use std::collections::HashMap;
    use std::time::{Duration, Instant};
    use windows::core::{Interface, Result};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };

    /// Açık ses oturumları; yenileri için arada bir yeniden sorulur
    pub struct Levels {
        all: bool,
        com: bool,
        meters: Vec<(String, IAudioMeterInformation)>,
        asked: Option<Instant>,
    }

    impl Levels {
        pub fn new(all: bool) -> Self {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            Self {
                all,
                com,
                meters: Vec::new(),
                asked: None,
            }
        }

        /// En yüksek düzeydeki uygulama
        pub fn loudest(&mut self) -> (String, f32) {
            if self.asked.map_or(true, |t| t.elapsed() > Duration::from_secs(2)) {
                self.asked = Some(Instant::now());
                self.meters = unsafe { meters(self.all) }.unwrap_or_default();
            }
            let level = |m: &IAudioMeterInformation| unsafe { m.GetPeakValue() }.unwrap_or(0.0);
            self.meters
                .iter()
                .map(|(n, m)| (n, level(m)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or((String::new(), 0.0), |(n, v)| (n.clone(), v))
        }
    }

    impl Drop for Levels {
        fn drop(&mut self) {
            self.meters.clear();
            if self.com {
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Bütün ses çıkışlarındaki uygulamalar (Discord'un sesi başka kulaklığa gidebilir)
    unsafe fn meters(all: bool) -> Result<Vec<(String, IAudioMeterInformation)>> {
        let names = processes();
        let me = std::process::id();
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let Ok(manager) = list.Item(i)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(sessions) = manager.GetSessionEnumerator() else {
                continue;
            };
            for k in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(s) = sessions
                    .GetSession(k)
                    .and_then(|s| s.cast::<IAudioSessionControl2>())
                else {
                    continue;
                };
                let pid = s.GetProcessId().unwrap_or(0);
                // 0: Windows'un kendi sesleri
                if pid == 0 || pid == me || s.GetState() == Ok(AudioSessionStateExpired) {
                    continue;
                }
                let name = who(pid, &names);
                let voice = name.iter().find_map(|n| voice_app(n));
                let shown = match (voice, all) {
                    (Some(v), _) => v.to_owned(),
                    (None, true) => name.first().cloned().unwrap_or_default(),
                    (None, false) => continue,
                };
                if let Ok(m) = s.cast::<IAudioMeterInformation>() {
                    out.push((shown, m));
                }
            }
        }
        Ok(out)
    }

    /// Uygulamanın ve onu açanların adları: Teams ve WhatsApp'ın sesi WebView2 alt sürecinden gelir
    fn who(pid: u32, names: &HashMap<u32, (u32, String)>) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = pid;
        while let Some((parent, name)) = names.get(&at).filter(|_| out.len() < 4) {
            out.push(name.clone());
            if !name.to_lowercase().contains("webview2") {
                break;
            }
            at = *parent;
        }
        out
    }

    unsafe fn processes() -> HashMap<u32, (u32, String)> {
        let mut out = HashMap::new();
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let n = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..n]);
            let name = name.strip_suffix(".exe").map(str::to_owned).unwrap_or(name);
            out.insert(e.th32ProcessID, (e.th32ParentProcessID, name));
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_chat_apps() {
        for (exe, name) in [
            ("Discord.exe", "Discord"),
            ("DiscordPTB.exe", "Discord"),
            ("DiscordCanary.exe", "Discord"),
            ("ms-teams.exe", "Teams"),
            ("ts3client_win64.exe", "TeamSpeak"),
            ("Zoom.exe", "Zoom"),
        ] {
            assert_eq!(voice_app(exe), Some(name), "{exe}");
        }
        for exe in [
            "chrome.exe",
            "Zoomer.exe",
            "signalrgb.exe",
            "elementary.exe",
            "spotify.exe",
        ] {
            assert_eq!(voice_app(exe), None, "{exe}");
        }
    }

    #[test]
    fn talking_starts_fast_and_ends_after_a_pause() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut e = Ear::default();
        assert!(!e.hear(0.3, at(0), false)); // tek bir tık sesi yetmez
        assert!(e.hear(0.3, at(100), false));
        // heceler arası boşluk
        assert!(e.hear(0.0, at(900), false));
        assert!(e.hear(0.2, at(1100), false));
        assert!(e.hear(0.0, at(2400), false));
        assert!(!e.hear(0.0, at(2600), false));
        assert!(!e.hear(0.01, at(5000), false)); // gürültü
    }

    #[test]
    fn short_beeps_from_other_apps_are_ignored() {
        let t0 = Instant::now();
        let mut e = Ear::default();
        let mut on = false;
        for ms in (0..600).step_by(60) {
            on |= e.hear(0.5, t0 + Duration::from_millis(ms), true);
        }
        for ms in (600..3000).step_by(60) {
            on |= e.hear(0.0, t0 + Duration::from_millis(ms), true);
        }
        assert!(!on);
        for ms in (3000..4200).step_by(60) {
            on |= e.hear(0.5, t0 + Duration::from_millis(ms), true);
        }
        assert!(on);
    }
}
