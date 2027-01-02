//! Rust, jam.rs, "Birlikte dinle" — sunucusuz. Ev sahibi bir TCP kapısı açar, konuklar kodla bağlanır; aynı ağda ya da
//! Tailscale/Radmin gibi bir VPN'de çalışır. Ses gitmez: yalnızca parça kimliği, konum ve oynat/duraklat gider,
//! herkes parçayı SoundCloud'dan kendisi çalar. Satır başına bir JSON; satırlar 4 KB ile sınırlıdır.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub type Res<T> = Result<T, String>;
pub type Notify = Arc<dyn Fn(Event) + Send + Sync>;

pub const PORT: u16 = 47_615;
const VERSION: u32 = 1;
pub const MAX_GUESTS: usize = 15;
const MAX_LINE: u64 = 4096;
/// Bu kadar süre hiç veri gelmezse bağlantı kopmuş sayılır (ping 4 sn'de bir)
const DEAD: Duration = Duration::from_secs(15);
const PING_EVERY: Duration = Duration::from_secs(4);
/// Henüz kodunu göstermemiş bağlantı sayısı sınırı
const MAX_WAITING: usize = 8;
/// Bir konuk bu aralıktan sık parça ekleyemez
const ADD_EVERY: Duration = Duration::from_secs(2);

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Wire {
    Hello {
        v: u32,
        name: String,
        key: u32,
    },
    Welcome {
        host: String,
    },
    Refused {
        why: String,
    },
    State {
        track: u64,
        pos_ms: u64,
        playing: bool,
        /// ev sahibinin saatinde ölçüldüğü an, ms
        at: u64,
        next: Vec<u64>,
        /// bu parçalardan YouTube'dakilerin videoları
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tube: Vec<String>,
    },
    People {
        names: Vec<String>,
    },
    Add {
        track: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tube: Option<String>,
    },
    Ping {
        c: u64,
    },
    Pong {
        c: u64,
        s: u64,
    },
}

/// Ev sahibinin çaldığı şey
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub track: u64,
    pub pos_ms: u64,
    pub playing: bool,
    pub next: Vec<u64>,
}

/// Arka plandan arayüze
#[derive(Clone, Debug)]
pub enum Event {
    /// konuk: bağlandı (ev sahibinin adı)
    Joined(String),
    /// konuk: ev sahibinin durumu; `pos_ms` tam `seen` anındaki konumdur
    State { state: State, seen: Instant },
    /// ev sahibi dahil dinleyenler
    People(Vec<String>),
    /// ev sahibi: konuk parça ekledi
    Add { track: u64, by: String },
    /// bağlantı bitti (neden)
    Closed(String),
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn clip_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).take(24).collect();
    let s = s.trim().to_owned();
    if s.is_empty() {
        t!("Misafir", "Guest").to_owned()
    } else {
        s
    }
}

// ---------------------------------------------------------------- kod

/// Karışan harfler (I, L, O, U) yok
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn check3(v: u128) -> u128 {
    let mut x = v;
    let mut c = 5u128;
    while x > 0 {
        c = (c * 3 + (x & 7)) % 8;
        x >>= 3;
    }
    c
}

/// Adres + kapı + gizli anahtar (24 bit) → "XXXXX-XXXXX-XXXXX"
pub fn encode(ip: Ipv4Addr, port: u16, key: u32) -> String {
    let v = ((u32::from(ip) as u128) << 40) | ((port as u128) << 24) | (key & 0xFF_FFFF) as u128;
    let v = (v << 3) | check3(v);
    let mut s = String::new();
    for i in (0..15).rev() {
        s.push(ALPHABET[((v >> (i * 5)) & 31) as usize] as char);
        if i == 10 || i == 5 {
            s.push('-');
        }
    }
    s
}

/// Kodu çözer; yazım hatasında None (denetim basamağı tutmaz)
pub fn decode(code: &str) -> Option<(Ipv4Addr, u16, u32)> {
    let mut v = 0u128;
    let mut n = 0;
    for c in code.chars().filter(|c| !c.is_whitespace() && *c != '-') {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        let i = ALPHABET.iter().position(|a| *a as char == c)?;
        v = (v << 5) | i as u128;
        n += 1;
    }
    if n != 15 {
        return None;
    }
    let (body, chk) = (v >> 3, v & 7);
    if check3(body) != chk {
        return None;
    }
    let ip = Ipv4Addr::from((body >> 40) as u32);
    Some((ip, (body >> 24) as u16, (body & 0xFF_FFFF) as u32))
}

/// `to` adresine hangi ağ bağdaştırıcısından gidileceği (paket göndermez; yalnızca yönlendirme tablosuna bakar)
pub fn route(to: Ipv4Addr) -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect((to, 80)).ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// Konukların bağlanabileceği adreslerimiz: yerel ağ ve açıksa bilinen VPN'ler (ad boşsa yerel ağ)
pub fn addresses() -> Vec<(&'static str, Ipv4Addr)> {
    const VPNS: [(&str, Ipv4Addr, u32); 3] = [
        // (ad, ağdaki bir adres, ağ maskesi)
        ("Radmin VPN", Ipv4Addr::new(26, 0, 0, 1), 0xFF00_0000),
        ("Hamachi", Ipv4Addr::new(25, 0, 0, 1), 0xFF00_0000),
        ("Tailscale", Ipv4Addr::new(100, 100, 100, 100), 0xFFC0_0000),
    ];
    let mut v: Vec<(&'static str, Ipv4Addr)> = Vec::new();
    if let Some(ip) = route(Ipv4Addr::new(8, 8, 8, 8)) {
        v.push(("", ip));
    }
    for (name, probe, mask) in VPNS {
        let ours = route(probe).filter(|ip| u32::from(*ip) & mask == u32::from(probe) & mask);
        if let Some(ip) = ours.filter(|ip| v.iter().all(|x| x.1 != *ip)) {
            v.push((name, ip));
        }
    }
    if v.is_empty() {
        v.push(("", Ipv4Addr::LOCALHOST));
    }
    v
}

// ---------------------------------------------------------------- satır okuma/yazma

fn send(s: &mut TcpStream, m: &Wire) -> Res<()> {
    let mut line = serde_json::to_string(m).map_err(|e| e.to_string())?;
    line.push('\n');
    s.write_all(line.as_bytes()).map_err(|e| e.to_string())
}

/// Bir satır oku; bağlantı bittiyse ya da satır fazla uzunsa hata
fn recv(r: &mut BufReader<TcpStream>) -> Res<Wire> {
    let mut line = Vec::new();
    let n = r
        .by_ref()
        .take(MAX_LINE)
        .read_until(b'\n', &mut line)
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("bağlantı kapandı".into());
    }
    if line.last() != Some(&b'\n') {
        return Err("satır çok uzun".into());
    }
    serde_json::from_slice(&line).map_err(|e| e.to_string())
}

fn prepare(s: &TcpStream) {
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(DEAD));
    let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
}

// ---------------------------------------------------------------- ev sahibi

struct Seat {
    id: u64,
    name: String,
    stream: TcpStream,
}

struct HostShared {
    name: String,
    key: u32,
    stop: AtomicBool,
    allow_add: AtomicBool,
    waiting: AtomicUsize,
    seats: Mutex<Vec<Seat>>,
    last: Mutex<Option<Wire>>,
    notify: Notify,
}

impl HostShared {
    fn broadcast(&self, m: &Wire) {
        let mut seats = self.seats.lock().unwrap();
        // yazılamayan bağlantı kapatılır; okuyucu thread'i koltuğu boşaltır
        for s in seats.iter_mut() {
            if send(&mut s.stream, m).is_err() {
                let _ = s.stream.shutdown(Shutdown::Both);
            }
        }
    }

    fn people(&self) {
        let mut names = vec![self.name.clone()];
        names.extend(self.seats.lock().unwrap().iter().map(|s| s.name.clone()));
        self.broadcast(&Wire::People { names: names.clone() });
        (self.notify)(Event::People(names));
    }
}

/// Açık oturum; bırakılınca kapı kapanır ve konuklar ayrılır
pub struct Host {
    sh: Arc<HostShared>,
    port: u16,
}

impl Host {
    pub fn start(name: &str, notify: Notify) -> Res<Self> {
        let listener = (PORT..PORT + 8)
            .chain(std::iter::once(0))
            .find_map(|p| TcpListener::bind((Ipv4Addr::UNSPECIFIED, p)).ok())
            .ok_or_else(|| t!("bağlantı kapısı açılamadı", "couldn't open a port").to_owned())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let mut rng = seed ^ ((std::process::id() as u64) << 32) | 1;
        for _ in 0..8 {
            crate::util::next_rand(&mut rng);
        }
        let sh = Arc::new(HostShared {
            name: clip_name(name),
            key: (rng >> 20) as u32 & 0xFF_FFFF,
            stop: AtomicBool::new(false),
            allow_add: AtomicBool::new(true),
            waiting: AtomicUsize::new(0),
            seats: Mutex::new(Vec::new()),
            last: Mutex::new(None),
            notify,
        });
        let s2 = sh.clone();
        std::thread::Builder::new()
            .name("jam-host".into())
            .spawn(move || accept_loop(listener, s2))
            .map_err(|e| e.to_string())?;
        Ok(Self { sh, port })
    }

    pub fn code(&self, ip: Ipv4Addr) -> String {
        encode(ip, self.port, self.sh.key)
    }

    #[cfg(test)]
    fn port(&self) -> u16 {
        self.port
    }

    pub fn set_allow_add(&self, on: bool) {
        self.sh.allow_add.store(on, Relaxed);
    }

    /// Durumu herkese duyur (yeni gelen konuk da son durumu alır)
    pub fn publish(&self, s: &State) {
        let m = Wire::State {
            track: s.track,
            pos_ms: s.pos_ms,
            playing: s.playing,
            at: now_ms(),
            next: s.next.iter().copied().take(20).collect(),
            tube: std::iter::once(&s.track)
                .chain(s.next.iter().take(20))
                .filter_map(|id| crate::yt::video_of(*id))
                .collect(),
        };
        *self.sh.last.lock().unwrap() = Some(m.clone());
        self.sh.broadcast(&m);
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.sh.stop.store(true, Relaxed);
        for s in self.sh.seats.lock().unwrap().drain(..) {
            let _ = s.stream.shutdown(Shutdown::Both);
        }
    }
}

fn accept_loop(l: TcpListener, sh: Arc<HostShared>) {
    let mut next_id = 1u64;
    while !sh.stop.load(Relaxed) {
        match l.accept() {
            Ok((stream, _)) => {
                if sh.waiting.load(Relaxed) >= MAX_WAITING {
                    continue;
                }
                sh.waiting.fetch_add(1, Relaxed);
                let _ = stream.set_nonblocking(false);
                let (sh, id) = (sh.clone(), next_id);
                next_id += 1;
                let _ = std::thread::Builder::new()
                    .name("jam-guest".into())
                    .spawn(move || serve(stream, id, sh));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(80)),
        }
    }
}

/// Bağlananın kodunu denetle; geçerliyse (adı, okuyucu, yazıcı)
fn admit(stream: TcpStream, sh: &HostShared) -> Option<(String, BufReader<TcpStream>, TcpStream)> {
    prepare(&stream);
    let mut out = stream.try_clone().ok()?;
    let mut r = BufReader::new(stream);
    match recv(&mut r) {
        Ok(Wire::Hello { v, name, key }) => {
            let why = if key != sh.key {
                // yanlış anahtarları yavaşlat: 24 bitlik kod denenerek bulunamasın
                std::thread::sleep(Duration::from_millis(600));
                Some(t!("kod yanlış", "wrong code"))
            } else if v != VERSION {
                Some(t!(
                    "RustCloud sürümleri uyuşmuyor",
                    "the RustCloud versions don't match"
                ))
            } else if sh.seats.lock().unwrap().len() >= MAX_GUESTS {
                Some(t!("oda dolu", "the room is full"))
            } else {
                None
            };
            if let Some(w) = why {
                let _ = send(&mut out, &Wire::Refused { why: w.into() });
                return None;
            }
            Some((clip_name(&name), r, out))
        }
        _ => None,
    }
}

fn serve(stream: TcpStream, id: u64, sh: Arc<HostShared>) {
    let guest = admit(stream, &sh);
    sh.waiting.fetch_sub(1, Relaxed);
    let Some((name, mut r, mut out)) = guest else {
        return;
    };
    let hello = Wire::Welcome {
        host: sh.name.clone(),
    };
    if send(&mut out, &hello).is_err() {
        return;
    }
    {
        let last = sh.last.lock().unwrap().clone();
        let mut seats = sh.seats.lock().unwrap();
        if sh.stop.load(Relaxed) {
            return;
        }
        if let Some(m) = last {
            let _ = send(&mut out, &m);
        }
        seats.push(Seat {
            id,
            name: name.clone(),
            stream: out,
        });
    }
    sh.people();
    let mut last_add: Option<Instant> = None;
    while let Ok(m) = recv(&mut r) {
        match m {
            Wire::Ping { c } => {
                let mut seats = sh.seats.lock().unwrap();
                if let Some(s) = seats.iter_mut().find(|s| s.id == id) {
                    let _ = send(&mut s.stream, &Wire::Pong { c, s: now_ms() });
                }
            }
            Wire::Add { track, tube } => {
                if let Some(v) = &tube {
                    crate::yt::learn(v);
                }
                let ok = last_add.map_or(true, |t| t.elapsed() >= ADD_EVERY);
                if ok && sh.allow_add.load(Relaxed) {
                    last_add = Some(Instant::now());
                    (sh.notify)(Event::Add {
                        track,
                        by: name.clone(),
                    });
                }
            }
            _ => {}
        }
    }
    sh.seats.lock().unwrap().retain(|s| s.id != id);
    if !sh.stop.load(Relaxed) {
        sh.people();
    }
}

// ---------------------------------------------------------------- konuk

struct GuestShared {
    stop: AtomicBool,
    out: Mutex<Option<TcpStream>>,
    /// ev sahibinin saati - bizim saatimiz, ms
    offset: AtomicI64,
    /// şimdiye kadarki en kısa gidiş-dönüş (en güvenilir saat ölçümü)
    best_rtt: AtomicU64,
}

pub struct Guest {
    sh: Arc<GuestShared>,
}

impl Guest {
    /// Arka planda bağlanır; sonuç `notify` ile gelir
    pub fn join(addr: SocketAddr, key: u32, name: &str, notify: Notify) -> Res<Self> {
        let sh = Arc::new(GuestShared {
            stop: AtomicBool::new(false),
            out: Mutex::new(None),
            offset: AtomicI64::new(0),
            best_rtt: AtomicU64::new(u64::MAX),
        });
        let (s2, name) = (sh.clone(), clip_name(name));
        std::thread::Builder::new()
            .name("jam-join".into())
            .spawn(move || {
                let why = guest_loop(addr, key, name, &s2, &notify)
                    .err()
                    .unwrap_or_else(|| t!("oturum kapandı", "the session ended").into());
                if !s2.stop.load(Relaxed) {
                    notify(Event::Closed(why));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { sh })
    }

    /// Ev sahibinin sırasına parça öner
    pub fn add(&self, track: u64) {
        if let Some(s) = self.sh.out.lock().unwrap().as_mut() {
            let _ = send(
                s,
                &Wire::Add {
                    track,
                    tube: crate::yt::video_of(track),
                },
            );
        }
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        self.sh.stop.store(true, Relaxed);
        if let Some(s) = self.sh.out.lock().unwrap().take() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

fn guest_loop(addr: SocketAddr, key: u32, name: String, sh: &Arc<GuestShared>, notify: &Notify) -> Res<()> {
    let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(6)).map_err(|_| {
        tf!(
            "{} adresine bağlanılamadı; aynı ağda mısınız?",
            "couldn't reach {}; are you on the same network?",
            addr.ip()
        )
    })?;
    prepare(&stream);
    let mut out = stream.try_clone().map_err(|e| e.to_string())?;
    let mut r = BufReader::new(stream);
    send(
        &mut out,
        &Wire::Hello {
            v: VERSION,
            name,
            key,
        },
    )?;
    match recv(&mut r)? {
        Wire::Welcome { host } => notify(Event::Joined(clip_name(&host))),
        Wire::Refused { why } => return Err(why),
        _ => return Err("beklenmeyen yanıt".into()),
    }
    *sh.out.lock().unwrap() = Some(out);
    let s2 = sh.clone();
    let _ = std::thread::Builder::new()
        .name("jam-ping".into())
        .spawn(move || {
            // ilk saniyelerde sık: saat farkı çabuk otursun
            for k in 0u32.. {
                if s2.stop.load(Relaxed) {
                    return;
                }
                let sent = match s2.out.lock().unwrap().as_mut() {
                    Some(s) => send(s, &Wire::Ping { c: now_ms() }).is_ok(),
                    None => false,
                };
                if !sent {
                    return;
                }
                std::thread::sleep(if k < 6 {
                    Duration::from_millis(250)
                } else {
                    PING_EVERY
                });
            }
        });
    let result = loop {
        match recv(&mut r) {
            Ok(Wire::State {
                track,
                pos_ms,
                playing,
                at,
                next,
                tube,
            }) => {
                for v in &tube {
                    crate::yt::learn(v);
                }
                let seen = Instant::now();
                let host_now = now_ms() as i64 + sh.offset.load(Relaxed);
                // yolda geçen süre kadar ilerlet (saat henüz ölçülmediyse 0)
                let known = sh.best_rtt.load(Relaxed) != u64::MAX;
                let late = if playing && known {
                    (host_now - at as i64).clamp(0, 10_000) as u64
                } else {
                    0
                };
                notify(Event::State {
                    state: State {
                        track,
                        pos_ms: pos_ms + late,
                        playing,
                        next,
                    },
                    seen,
                });
            }
            Ok(Wire::Pong { c, s }) => {
                let now = now_ms();
                let rtt = now.saturating_sub(c);
                if rtt <= sh.best_rtt.load(Relaxed) {
                    sh.best_rtt.store(rtt, Relaxed);
                    sh.offset.store(s as i64 + rtt as i64 / 2 - now as i64, Relaxed);
                }
            }
            Ok(Wire::People { names }) => notify(Event::People(
                names.iter().take(MAX_GUESTS + 1).map(|n| clip_name(n)).collect(),
            )),
            Ok(_) => {}
            Err(_) if sh.stop.load(Relaxed) => break Ok(()),
            Err(_) => {
                break Err(t!(
                    "ev sahibi oturumu kapattı ya da bağlantı koptu",
                    "the host ended the session or the connection dropped"
                )
                .into())
            }
        }
    };
    *sh.out.lock().unwrap() = None;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};

    fn pipe() -> (Notify, Receiver<Event>) {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        (
            Arc::new(move |e| {
                let _ = tx.lock().unwrap().send(e);
            }),
            rx,
        )
    }

    /// `f` Some döndürene kadar olayları gez
    fn wait<T>(rx: &Receiver<Event>, f: impl Fn(&Event) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(5);
        while let Ok(e) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            if let Some(v) = f(&e) {
                return v;
            }
        }
        panic!("beklenen olay gelmedi");
    }

    #[test]
    fn code_round_trip_and_typos() {
        let ip = Ipv4Addr::new(192, 168, 1, 37);
        let code = encode(ip, PORT, 0xABCDEF);
        assert_eq!(code.len(), 17);
        assert_eq!(decode(&code), Some((ip, PORT, 0xABCDEF)));
        assert_eq!(
            decode(&code.to_lowercase().replace('-', " ")),
            Some((ip, PORT, 0xABCDEF))
        );
        assert_eq!(decode("merhaba"), None);
        assert_eq!(decode(""), None);
        // tek harf yanlışlarının çoğu denetimde yakalanır
        let plain: Vec<char> = code.replace('-', "").chars().collect();
        let (mut bad, mut all) = (0, 0);
        for i in 0..plain.len() {
            for a in ALPHABET {
                let mut c = plain.clone();
                if c[i] == *a as char {
                    continue;
                }
                c[i] = *a as char;
                all += 1;
                bad += usize::from(decode(&c.iter().collect::<String>()).is_none());
            }
        }
        assert!(bad * 10 > all * 7, "{bad}/{all}");
    }

    #[test]
    fn host_and_guest_stay_in_step() {
        let (hn, hrx) = pipe();
        let host = Host::start("Ev", hn).unwrap();
        host.publish(&State {
            track: 5,
            pos_ms: 60_000,
            playing: true,
            next: vec![6, 7],
        });
        let (gn, grx) = pipe();
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, host.port()));
        let guest = Guest::join(addr, host.sh.key, "Konuk", gn).unwrap();
        let name = wait(&grx, |e| match e {
            Event::Joined(h) => Some(h.clone()),
            _ => None,
        });
        assert_eq!(name, "Ev");
        // odaya sonradan giren son durumu alır
        let st = wait(&grx, |e| match e {
            Event::State { state, .. } => Some(state.clone()),
            _ => None,
        });
        assert_eq!((st.track, st.playing, st.next.clone()), (5, true, vec![6, 7]));
        let names = wait(&hrx, |e| match e {
            Event::People(n) if n.len() == 2 => Some(n.clone()),
            _ => None,
        });
        assert_eq!(names, vec!["Ev".to_owned(), "Konuk".to_owned()]);
        // saat farkı ölçüldükten sonra yol gecikmesi eklenir, konum geri kalmaz
        std::thread::sleep(Duration::from_millis(400));
        host.publish(&State {
            track: 6,
            pos_ms: 1000,
            playing: true,
            next: vec![],
        });
        let p = wait(&grx, |e| match e {
            Event::State { state, .. } if state.track == 6 => Some(state.pos_ms),
            _ => None,
        });
        assert!((1000..1300).contains(&p), "{p}");
        // öneri: ilk geçer, hemen ardından gelen elenir
        guest.add(99);
        guest.add(100);
        let (track, by) = wait(&hrx, |e| match e {
            Event::Add { track, by } => Some((*track, by.clone())),
            _ => None,
        });
        assert_eq!((track, by.as_str()), (99, "Konuk"));
        drop(guest);
        wait(&hrx, |e| {
            matches!(e, Event::People(n) if n.len() == 1).then_some(())
        });
        assert!(!hrx.try_iter().any(|e| matches!(e, Event::Add { .. })));
    }

    #[test]
    fn wrong_key_and_garbage_are_refused() {
        let (hn, hrx) = pipe();
        let host = Host::start("Ev", hn).unwrap();
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, host.port()));
        let (gn, grx) = pipe();
        let _g = Guest::join(addr, host.sh.key ^ 1, "x", gn).unwrap();
        wait(&grx, |e| matches!(e, Event::Closed(_)).then_some(()));
        // satır sonu olmayan uzun çöp: oda etkilenmez
        let mut s = TcpStream::connect(addr).unwrap();
        let _ = s.write_all(&vec![b'a'; 20_000]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(host.sh.seats.lock().unwrap().is_empty());
        assert!(!hrx.try_iter().any(|e| matches!(e, Event::Add { .. })));
    }

    #[test]
    fn guest_hears_when_host_leaves() {
        let (hn, _hrx) = pipe();
        let host = Host::start("Ev", hn).unwrap();
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, host.port()));
        let (gn, grx) = pipe();
        let _g = Guest::join(addr, host.sh.key, "", gn).unwrap();
        wait(&grx, |e| matches!(e, Event::Joined(_)).then_some(()));
        drop(host);
        wait(&grx, |e| matches!(e, Event::Closed(_)).then_some(()));
    }
}
