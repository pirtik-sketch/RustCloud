//! Rust, discord.rs, Discord Rich Presence — yerel IPC (Windows: named pipe, Linux/macOS: unix socket), ek bağımlılık yok

use serde_json::json;
use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// discord.com/developers/applications → uygulama → "Application ID".
/// Boşken Discord durumu kapalıdır.
pub const APP_ID: &str = "1579837690738769922";

const RETRY: Duration = Duration::from_secs(15);

#[derive(Clone, PartialEq, Debug)]
pub struct Activity {
    pub title: String,
    pub artist: String,
    pub url: Option<String>,
    pub art: Option<String>,
    /// unix ms; duraklatılmışken None
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub paused_label: Option<String>,
    pub button_label: String,
}

pub struct Discord {
    tx: Sender<Option<Activity>>,
}

impl Discord {
    pub fn available() -> bool {
        !APP_ID.is_empty()
    }

    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        if Self::available() {
            let _ = std::thread::Builder::new()
                .name("discord".into())
                .spawn(move || run(rx));
        }
        Self { tx }
    }

    /// None → durumu temizle
    pub fn set(&self, activity: Option<Activity>) {
        let _ = self.tx.send(activity);
    }
}

trait Pipe: Read + Write + Send {}
impl<T: Read + Write + Send> Pipe for T {}

struct Conn {
    pipe: Box<dyn Pipe>,
    nonce: u64,
}

impl Conn {
    fn connect() -> std::io::Result<Self> {
        let pipe = open_pipe()?;
        let mut c = Self { pipe, nonce: 0 };
        c.send(0, &json!({ "v": 1, "client_id": APP_ID }))?;
        c.recv()?; // READY ya da hata; ikisinde de okumak gerekir
        Ok(c)
    }

    fn send(&mut self, op: u32, payload: &serde_json::Value) -> std::io::Result<()> {
        let body = serde_json::to_vec(payload)?;
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(&op.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(&body);
        self.pipe.write_all(&frame)?;
        self.pipe.flush()
    }

    fn recv(&mut self) -> std::io::Result<()> {
        let mut head = [0u8; 8];
        self.pipe.read_exact(&mut head)?;
        let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if len > 64 * 1024 {
            return Err(std::io::Error::other("discord: beklenmedik çerçeve boyutu"));
        }
        let mut body = vec![0u8; len];
        self.pipe.read_exact(&mut body)?;
        if op == 2 {
            return Err(std::io::Error::other("discord bağlantıyı kapattı"));
        }
        Ok(())
    }

    fn set_activity(&mut self, a: &Option<Activity>) -> std::io::Result<()> {
        self.nonce += 1;
        let activity = a.as_ref().map(to_json);
        self.send(
            1,
            &json!({
                "cmd": "SET_ACTIVITY",
                "args": { "pid": std::process::id(), "activity": activity },
                "nonce": self.nonce.to_string(),
            }),
        )?;
        self.recv()
    }
}

/// Discord alan sınırları: metin 2–128 karakter, düğme etiketi ≤ 32.
fn clip(s: &str, max: usize) -> String {
    let mut out: String = s.chars().take(max).collect();
    while out.chars().count() < 2 {
        out.push(' ');
    }
    out
}

/// "Sanatçı – Şarkı"; adın içinde sanatçı zaten geçiyorsa yalnızca ad
fn song_line(a: &Activity) -> String {
    let (artist, title) = (a.artist.trim(), a.title.trim());
    if artist.is_empty() || title.to_lowercase().contains(&artist.to_lowercase()) {
        return title.to_owned();
    }
    format!("{artist} – {title}")
}

fn to_json(a: &Activity) -> serde_json::Value {
    let mut act = json!({
        "type": 2, // "Listening to"
        // üye listesinde uygulamanın adı yerine "details" yazsın (0 ad, 1 state, 2 details);
        // RustCloud adı profildeki kartta kalır
        "status_display_type": 2,
        "details": clip(&song_line(a), 128),
        "assets": {
            "large_image": a.art.clone().unwrap_or_else(|| "logo".into()),
            "large_text": "RustCloud",
        },
    });
    if let Some(paused) = &a.paused_label {
        act["state"] = json!(clip(paused, 128));
    }
    if let (Some(start), Some(end)) = (a.start_ms, a.end_ms) {
        act["timestamps"] = json!({ "start": start, "end": end });
    }
    if let Some(url) = a.url.as_ref().filter(|u| u.starts_with("https://")) {
        act["buttons"] = json!([{ "label": clip(&a.button_label, 32), "url": url }]);
    }
    act
}

fn run(rx: Receiver<Option<Activity>>) {
    let mut conn: Option<Conn> = None;
    let mut want: Option<Activity> = None;
    let mut sent: Option<Option<Activity>> = None;
    let mut last_try: Option<Instant> = None;
    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(a) => want = a,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while let Ok(a) = rx.try_recv() {
            want = a;
        }
        if conn.is_none() && last_try.map_or(true, |t| t.elapsed() >= RETRY) {
            last_try = Some(Instant::now());
            conn = Conn::connect().ok(); // Discord kapalıysa sessizce sonra tekrar dene
            sent = None;
        }
        if let Some(c) = conn.as_mut() {
            if sent.as_ref() != Some(&want) {
                match c.set_activity(&want) {
                    Ok(()) => sent = Some(want.clone()),
                    Err(_) => conn = None,
                }
            }
        }
    }
    if let Some(mut c) = conn {
        let _ = c.set_activity(&None);
    }
}

#[cfg(windows)]
fn open_pipe() -> std::io::Result<Box<dyn Pipe>> {
    let mut last = std::io::Error::other("discord çalışmıyor");
    for i in 0..10 {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\.\pipe\discord-ipc-{i}"))
        {
            Ok(f) => return Ok(Box::new(f)),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(unix)]
fn open_pipe() -> std::io::Result<Box<dyn Pipe>> {
    use std::os::unix::net::UnixStream;
    let base = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .unwrap_or_else(|| "/tmp".into());
    let mut last = std::io::Error::other("discord çalışmıyor");
    for sub in [
        "",
        "app/com.discordapp.Discord/",
        "snap.discord/",
        ".flatpak/dev.vencord.Vesktop/xdg-run/",
    ] {
        for i in 0..10 {
            match UnixStream::connect(format!("{base}/{sub}discord-ipc-{i}")) {
                Ok(s) => {
                    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                    return Ok(Box::new(s));
                }
                Err(e) => last = e,
            }
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(artist: &str, title: &str) -> Activity {
        Activity {
            title: title.into(),
            artist: artist.into(),
            url: None,
            art: None,
            start_ms: Some(1),
            end_ms: Some(2),
            paused_label: None,
            button_label: "x".into(),
        }
    }

    #[test]
    fn member_list_shows_the_song() {
        let v = to_json(&song("Mavi Oda", "Kıyı"));
        assert_eq!(v["status_display_type"], 2);
        assert_eq!(v["details"], "Mavi Oda – Kıyı");
        assert!(v.get("state").is_none());
        assert_eq!(v["assets"]["large_text"], "RustCloud");
    }

    #[test]
    fn artist_is_not_repeated() {
        assert_eq!(song_line(&song("mavi oda", "Mavi Oda - Kıyı")), "Mavi Oda - Kıyı");
        assert_eq!(song_line(&song(" ", "Kıyı")), "Kıyı");
    }

    #[test]
    fn paused_is_on_the_card_only() {
        let mut a = song("Mavi Oda", &"ş".repeat(200));
        a.paused_label = Some("Duraklatıldı".into());
        let v = to_json(&a);
        assert_eq!(v["state"], "Duraklatıldı");
        assert_eq!(v["details"].as_str().unwrap().chars().count(), 128);
    }
}
