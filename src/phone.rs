//! Rust, phone.rs, telefondan kumanda, parti modu ve yayın kartı — uygulamanın içindeki küçük HTTP sunucusu. Telefon
//! karekodu okutur, sayfa tarayıcıda açılır; kurulacak bir şey yoktur. Pencere uyurken de çalışır: çalanı ses
//! thread'inden, sırayı devam ettiriciden okur.
//! Güvenlik: yalnızca yerel ağdan (ve VPN'lerden) gelene, yalnızca IP adresiyle açılana (DNS oyunlarına kapalı) ve
//! yalnızca anahtarı bilene yanıt verir. Dört ayrı anahtar vardır: kumanda her şeyi yapar, misafir sıraya ekler, kart
//! okur, oyuncu bilmece yarışında cevap verir.

use crate::continuer::{self, Edit, Go, Shared as Cont};
use crate::player::Player;
use crate::remote::Cmd;
use crate::sc::{Res, Sc, Track};
use crate::util::next_rand;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const PORT: u16 = 47_631;
const MAX_CONN: usize = 64;
const MAX_HEAD: usize = 8 * 1024;
const MAX_BODY: usize = 4 * 1024;
/// Sayfaya gönderilen sıradaki parça sayısı
const NEXT_MAX: usize = 80;
/// Bir misafirin sırada bekleyebilecek şarkı sayısı ve iki ekleme arası
const GUEST_WAITING: usize = 5;
const GUEST_EVERY: Duration = Duration::from_secs(2);

const PAGE: &str = include_str!("../assets/phone.html");
const CARD: &str = include_str!("../assets/card.html");
const RACE: &str = include_str!("../assets/race.html");
/// Bilmece yarışına girebilecek telefon sayısı
const PLAYERS: usize = 30;
const ICON: &[u8] = include_bytes!("../assets/icon-256.png");

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Host,
    Guest,
    Card,
    /// bilmece yarışındaki oyuncu
    Player,
}

/// Bağlantıların sonundaki gizli anahtarlar; değişince eski karekodlar geçersiz kalır
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub host: String,
    pub guest: String,
    pub card: String,
    pub game: String,
}

impl Keys {
    pub fn fresh() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let spot = &seed as *const u64 as u64; // yığının yeri de her açılışta değişir
        let mut rng = seed ^ spot.rotate_left(32) ^ ((std::process::id() as u64) << 40) | 1;
        for _ in 0..16 {
            next_rand(&mut rng);
        }
        let mut key = || -> String {
            const ALPHABET: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
            (0..14)
                .map(|_| ALPHABET[(next_rand(&mut rng) >> 20) as usize % 32] as char)
                .collect()
        };
        Self {
            host: key(),
            guest: key(),
            card: key(),
            game: key(),
        }
    }

    /// Eksik anahtarları üret → değişen oldu mu; duranlar değişmez, verilmiş karekodlar geçerli kalır
    pub fn fill(&mut self) -> bool {
        let new = Self::fresh();
        let mut any = false;
        for (old, new) in [
            (&mut self.host, new.host),
            (&mut self.guest, new.guest),
            (&mut self.card, new.card),
            (&mut self.game, new.game),
        ] {
            if old.len() < 10 {
                *old = new;
                any = true;
            }
        }
        any
    }
}

/// Arayüzün bildirdikleri; pencere uyurken son hali geçerlidir
#[derive(Clone, PartialEq, Default)]
pub struct Info {
    pub liked: Arc<HashSet<u64>>,
    pub shuffle: bool,
    pub color: [u8; 3],
    /// misafirler şarkı ekleyebilir
    pub party: bool,
    /// telefondan kumanda açık
    pub remote: bool,
    /// bilmece yarışı açık
    pub race: bool,
    pub hide_explicit: bool,
    /// sözlerin altında çevirisi gösterilsin
    pub translate: bool,
}

/// Sunucudan arayüze
#[derive(Debug, Clone)]
pub enum Event {
    Joined(Role),
    Added {
        title: String,
        by: String,
    },
    Like(Box<Track>),
    Shuffle(bool),
    Repeat(u8),
    /// yarışa oyuncu girdi (aynı telefon aynı sırayla döner)
    Player {
        id: u32,
        name: String,
    },
    /// `q`. soruya cevap; ağın ve çizimin gecikmesi sayılmasın diye geldiği an
    Answer {
        id: u32,
        q: usize,
        k: usize,
        at: Instant,
    },
}

/// Sunucunun uygulamadan kullandıkları
pub struct Deps {
    pub sc: Arc<Sc>,
    pub player: Player,
    pub cont: Arc<Mutex<Cont>>,
    /// arayüzdeki ses düzeyi, 0..1 (f32 bitleri)
    pub volume: Arc<AtomicU32>,
    /// çal, duraklat, ses… (bkz. desktop.rs)
    pub run: Box<dyn Fn(Cmd) + Send + Sync>,
    pub tell: Box<dyn Fn(Event) + Send + Sync>,
    /// arayüz uyanıksa yeni kare çizsin
    pub wake: Box<dyn Fn() + Send + Sync>,
}

/// Misafirin son eklemesi ve sıradaki şarkıları
#[derive(Default)]
struct Adder {
    last: Option<Instant>,
    ids: Vec<u64>,
}

struct Hub {
    d: Deps,
    keys: Mutex<Keys>,
    info: Mutex<Info>,
    stop: AtomicBool,
    conns: AtomicUsize,
    /// açık sayfalar: kumanda, misafir, kart, oyuncu
    open: [AtomicUsize; 4],
    /// yayınlanan durum ve sırası
    state: Mutex<(u64, Arc<str>)>,
    news: Condvar,
    /// bilmece yarışının durumu ve girenlerin gizli adları
    race: Mutex<(u64, Arc<str>)>,
    race_news: Condvar,
    players: Mutex<Vec<String>>,
    /// arama sonuçlarında gösterilen parçalar: eklenince yeniden sorulmasın
    seen: Mutex<VecDeque<Track>>,
    /// parçayı kim ekledi
    by: Mutex<HashMap<u64, String>>,
    adders: Mutex<HashMap<IpAddr, Adder>>,
}

/// Çalışan sunucu; bırakılınca kapanır
pub struct Server {
    hub: Arc<Hub>,
    port: u16,
    /// yalnızca bu bilgisayardan açılabilir
    pub local_only: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Server {
    /// `local_only`: yalnızca yayın kartı kullanılacaksa dışarıya kapı açılmaz
    pub fn start(d: Deps, keys: Keys, info: Info, local_only: bool) -> Res<Self> {
        let ip = if local_only {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let listener = (PORT..PORT + 8)
            .chain(std::iter::once(0))
            .find_map(|p| TcpListener::bind((ip, p)).ok())
            .ok_or_else(|| t!("bağlantı kapısı açılamadı", "couldn't open a port").to_owned())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let hub = Arc::new(Hub {
            d,
            keys: Mutex::new(keys),
            info: Mutex::new(info),
            stop: AtomicBool::new(false),
            conns: AtomicUsize::new(0),
            open: Default::default(),
            state: Mutex::new((0, Arc::from("{}"))),
            news: Condvar::new(),
            race: Mutex::new((1, Arc::from("{}"))),
            race_news: Condvar::new(),
            players: Mutex::default(),
            seen: Mutex::default(),
            by: Mutex::default(),
            adders: Mutex::default(),
        });
        let (h1, h2) = (hub.clone(), hub.clone());
        let spawn = |name: &str, f: Box<dyn FnOnce() + Send>| {
            std::thread::Builder::new()
                .name(name.into())
                .spawn(f)
                .map_err(|e| e.to_string())
        };
        spawn("phone", Box::new(move || accept(&listener, &h1)))?;
        spawn("phone-state", Box::new(move || h2.pump()))?;
        Ok(Self {
            hub,
            port,
            local_only,
        })
    }

    pub fn set_keys(&self, k: Keys) {
        *lock(&self.hub.keys) = k;
        self.kick();
    }

    pub fn set_info(&self, i: Info) {
        let old = std::mem::replace(&mut *lock(&self.hub.info), i.clone());
        if (old.party, old.remote, old.race) != (i.party, i.remote, i.race) {
            self.kick();
        }
        if !i.race && old.race {
            lock(&self.hub.players).clear();
        }
    }

    /// Yarışın durumunu telefonlara gönder
    pub fn show_race(&self, v: &Value) {
        let mut r = lock(&self.hub.race);
        r.0 += 1;
        r.1 = Arc::from(v.to_string());
        drop(r);
        self.hub.race_news.notify_all();
    }

    /// Açık sayfalar uyansın: anahtarı geçmeyen düşer
    fn kick(&self) {
        lock(&self.hub.state).0 += 1;
        self.hub.news.notify_all();
        lock(&self.hub.race).0 += 1;
        self.hub.race_news.notify_all();
    }

    /// Açık sayfa sayıları
    pub fn open(&self, r: Role) -> usize {
        self.hub.open[r as usize].load(Relaxed)
    }

    pub fn link(&self, ip: Ipv4Addr, r: Role) -> String {
        let k = lock(&self.hub.keys);
        let (path, key) = match r {
            Role::Host => ("", &k.host),
            Role::Guest => ("", &k.guest),
            Role::Card => ("card", &k.card),
            Role::Player => ("quiz", &k.game),
        };
        format!("http://{ip}:{}/{path}#{key}", self.port)
    }

    /// Parçayı ekleyen misafir
    pub fn added_by(&self, id: u64) -> Option<String> {
        lock(&self.hub.by).get(&id).cloned()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.hub.stop.store(true, Relaxed);
        self.hub.news.notify_all();
        self.hub.race_news.notify_all();
    }
}

/// Telefonun ulaşabileceği adreslerimiz. VPN açıkken varsayılan yol ev ağından geçmeyebilir: yaygın modem
/// adreslerine hangi bağdaştırıcıdan gidildiğine de bakılır, ağ aynıysa ilk o gösterilir.
pub fn addresses() -> Vec<(&'static str, Ipv4Addr)> {
    const HOMES: [[u8; 3]; 16] = [
        [192, 168, 1],
        [192, 168, 0],
        [192, 168, 2],
        [192, 168, 3],
        [192, 168, 8],
        [192, 168, 10],
        [192, 168, 31],
        [192, 168, 43],
        [192, 168, 50],
        [192, 168, 68],
        [192, 168, 100],
        [192, 168, 137],
        [192, 168, 178],
        [10, 0, 0],
        [172, 16, 0],
        [172, 20, 10],
    ];
    let mut v: Vec<(&'static str, Ipv4Addr)> = Vec::new();
    for [a, b, c] in HOMES {
        let ip = crate::jam::route(Ipv4Addr::new(a, b, c, 1));
        if let Some(ip) = ip.filter(|ip| ip.octets()[..3] == [a, b, c]) {
            v.push(("", ip));
        }
    }
    for (net, ip) in crate::jam::addresses() {
        if v.iter().all(|x| x.1 != ip) {
            v.push((net, ip));
        }
    }
    v
}

fn accept(l: &TcpListener, hub: &Arc<Hub>) {
    while !hub.stop.load(Relaxed) {
        match l.accept() {
            Ok((s, from)) => {
                if !near(from.ip()) || hub.conns.load(Relaxed) >= MAX_CONN {
                    continue; // bağlantı kapanır
                }
                hub.conns.fetch_add(1, Relaxed);
                let h = hub.clone();
                let made = std::thread::Builder::new()
                    .name("phone-page".into())
                    .spawn(move || {
                        let _ = s.set_nonblocking(false);
                        let _ = h.serve(s, from);
                        h.conns.fetch_sub(1, Relaxed);
                    });
                if made.is_err() {
                    hub.conns.fetch_sub(1, Relaxed);
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(60)),
        }
    }
}

/// Bu bilgisayar, yerel ağ ya da bilinen VPN'ler (Tailscale, Radmin, Hamachi)
fn near(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            let vpn = a == 26 || a == 25 || (a == 100 && (64..128).contains(&b));
            v.is_loopback() || v.is_private() || v.is_link_local() || vpn
        }
        IpAddr::V6(v) => v.is_loopback(),
    }
}

/// Adres çubuğunda bir IP adresi olmalı: başka bir sitenin adı bu bilgisayara yönlendirilmiş olamaz
fn by_address(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(h, _)| h);
    name == "localhost" || name.parse::<Ipv4Addr>().is_ok()
}

/// Uzunluğu ve içeriği sürede belli etmeden karşılaştır
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && !b.is_empty() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

struct Request {
    post: bool,
    path: String,
    query: HashMap<String, String>,
    key: String,
    host: String,
    body: Vec<u8>,
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| u8::from_str_radix(std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?, 16).ok();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], hex(i)) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 2;
            }
            (b'+', _) => out.push(b' '),
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn read_request(s: &mut TcpStream) -> Option<Request> {
    let start = Instant::now();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEAD || start.elapsed() > Duration::from_secs(10) {
            return None;
        }
        let n = s.read(&mut chunk).ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = std::str::from_utf8(&buf[..head_end]).ok()?.to_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let post = match first.next()? {
        "GET" => false,
        "POST" => true,
        _ => return None,
    };
    let target = first.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let query: HashMap<String, String> = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (unescape(k), unescape(v)))
        .collect();
    let (mut host, mut key, mut len) = (String::new(), String::new(), 0usize);
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        match k.trim().to_ascii_lowercase().as_str() {
            "host" => host = v.trim().to_owned(),
            "x-key" => key = v.trim().to_owned(),
            "content-length" => len = v.trim().parse().ok()?,
            _ => {}
        }
    }
    if len > MAX_BODY {
        return None;
    }
    let mut body = buf.split_off(head_end + 4);
    while body.len() < len {
        if start.elapsed() > Duration::from_secs(10) {
            return None;
        }
        let n = s.read(&mut chunk).ok().filter(|n| *n > 0)?;
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    if key.is_empty() {
        key = query.get("k").cloned().unwrap_or_default();
    }
    Some(Request {
        post,
        path: path.to_owned(),
        query,
        key,
        host,
        body,
    })
}

fn reply(s: &mut TcpStream, code: u16, kind: &str, extra: &str, body: &[u8]) -> std::io::Result<()> {
    let word = match code {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {code} {word}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{extra}\r\n",
        body.len()
    );
    s.write_all(head.as_bytes())?;
    s.write_all(body)?;
    s.flush()
}

const JSON: &str = "application/json; charset=utf-8";
const HTML: &str = "text/html; charset=utf-8";
/// Sayfa yalnızca bu sunucuyla konuşur; kapaklar SoundCloud'dan gelir
const RULES: &str = "Cache-Control: no-store\r\nContent-Security-Policy: default-src 'none'; img-src 'self' https: data:; \
                     style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; manifest-src 'self'; \
                     base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n";
const FRESH: &str = "Cache-Control: no-store\r\n";

/// Telefondan gelen iş
#[derive(Deserialize)]
struct Do {
    c: String,
    #[serde(default)]
    id: u64,
    #[serde(default)]
    i: usize,
    #[serde(default)]
    to: usize,
    #[serde(default)]
    v: f64,
    #[serde(default)]
    list: String,
    #[serde(default)]
    name: String,
}

/// Yarıştaki telefondan: katıl ya da cevap ver
#[derive(Deserialize)]
struct RaceDo {
    c: String,
    token: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    q: usize,
    #[serde(default)]
    k: usize,
}

fn clean_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).take(20).collect();
    match s.trim() {
        "" => t!("Misafir", "Guest").to_owned(),
        n => n.to_owned(),
    }
}

/// Parçanın sayfaya giden özeti; kapak bilgisayardaysa "@" (sayfa onu bizden ister)
fn brief(t: &Track) -> Value {
    let art = t.art_url("t300x300").map(|u| match u.starts_with("https://") {
        true => u,
        false => "@".to_owned(),
    });
    json!({
        "id": t.id,
        "t": t.title(),
        "a": t.artist(),
        "art": art,
        "dur": t.duration_ms(),
        "ok": t.is_playable(),
        "note": t.note(),
        "file": t.is_file(),
    })
}

impl Hub {
    fn role(&self, key: &str) -> Option<Role> {
        let k = lock(&self.keys);
        let info = lock(&self.info);
        if same(key, &k.host) {
            info.remote.then_some(Role::Host)
        } else if same(key, &k.guest) {
            info.party.then_some(Role::Guest)
        } else if same(key, &k.card) {
            Some(Role::Card)
        } else if same(key, &k.game) {
            info.race.then_some(Role::Player)
        } else {
            None
        }
    }

    fn serve(&self, mut s: TcpStream, from: SocketAddr) -> std::io::Result<()> {
        s.set_nodelay(true)?;
        s.set_read_timeout(Some(Duration::from_secs(8)))?;
        s.set_write_timeout(Some(Duration::from_secs(8)))?;
        let Some(r) = read_request(&mut s) else {
            return Ok(());
        };
        if !by_address(&r.host) {
            return reply(&mut s, 403, "text/plain", "", b"");
        }
        let page = |s: &mut TcpStream, text: &str| {
            let lang = if crate::i18n::en() { "en" } else { "tr" };
            let text = text.replace("{{lang}}", lang);
            reply(s, 200, HTML, RULES, text.as_bytes())
        };
        match (r.post, r.path.as_str()) {
            (false, "/") => return page(&mut s, PAGE),
            (false, "/card") => return page(&mut s, CARD),
            (false, "/quiz") => return page(&mut s, RACE),
            (false, "/icon.png") => {
                return reply(&mut s, 200, "image/png", "Cache-Control: max-age=86400\r\n", ICON)
            }
            (false, "/app.webmanifest") => {
                let m = json!({
                    "name": "RustCloud", "short_name": "RustCloud", "display": "standalone", "start_url": "/",
                    "background_color": "#121212", "theme_color": "#121212",
                    "icons": [{"src": "/icon.png", "sizes": "256x256", "type": "image/png"}],
                });
                let kind = "application/manifest+json";
                return reply(&mut s, 200, kind, FRESH, m.to_string().as_bytes());
            }
            _ => {}
        }
        let Some(role) = self.role(&r.key) else {
            // denenerek bulunamasın
            std::thread::sleep(Duration::from_millis(400));
            return reply(&mut s, 403, JSON, FRESH, b"{\"error\":\"key\"}");
        };
        if (r.post, r.path.as_str()) == (false, "/api/events") {
            return self.stream(s, role);
        }
        if let Some((kind, bytes)) = self.picture(&r, role) {
            return reply(&mut s, 200, kind, "Cache-Control: max-age=600\r\n", &bytes);
        }
        let answer = match (r.post, r.path.as_str()) {
            (_, _) if role == Role::Card => None,
            (true, "/api/race") if role == Role::Player => {
                serde_json::from_slice(&r.body).ok().map(|d| self.race_work(d))
            }
            (_, _) if role == Role::Player => None,
            (true, "/api/do") => match serde_json::from_slice::<Do>(&r.body) {
                Ok(d) => Some(self.work(role, from.ip(), d)),
                Err(_) => None,
            },
            (false, "/api/search") => Some(self.search(r.query.get("q").map_or("", String::as_str))),
            (false, "/api/lists") if role == Role::Host => Some(Ok(self.lists())),
            (false, "/api/list") if role == Role::Host => {
                let id = r.query.get("id").map_or("", String::as_str);
                Some(Ok(self.show(self.list(id))))
            }
            (false, "/api/lyrics") => Some(self.lyrics()),
            _ => None,
        };
        let v = match answer {
            Some(Ok(v)) => v,
            Some(Err(e)) => json!({ "error": e }),
            None => return reply(&mut s, 404, JSON, FRESH, b"{}"),
        };
        reply(&mut s, 200, JSON, FRESH, v.to_string().as_bytes())
    }

    /// Bilgisayardaki dosyanın kapağı ve misafir karekodu
    fn picture(&self, r: &Request, role: Role) -> Option<(&'static str, Vec<u8>)> {
        match r.path.as_str() {
            "/api/cover" => {
                let id = r.query.get("id")?.parse().ok()?;
                let t = self.known(id)?;
                let url = t.art_url("t300x300").filter(|_| t.is_file())?;
                let b = self.d.sc.get_bytes(&url).ok()?;
                let kind = if b.starts_with(&[0x89, b'P']) {
                    "image/png"
                } else {
                    "image/jpeg"
                };
                Some((kind, b))
            }
            "/api/qr" if role == Role::Host && lock(&self.info).party => {
                let link = format!("http://{}/#{}", r.host, lock(&self.keys).guest);
                Some(("image/svg+xml", crate::qr::Qr::new(&link)?.svg().into_bytes()))
            }
            _ => None,
        }
    }

    // ---------- durum yayını

    /// Durumu her değiştiğinde açık sayfalara gönder
    fn stream(&self, mut s: TcpStream, role: Role) -> std::io::Result<()> {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-store\r\n\
                    Connection: close\r\nX-Accel-Buffering: no\r\n\r\nretry: 1500\n\n";
        s.write_all(head.as_bytes())?;
        let hello = json!({ "role": format!("{role:?}"), "party": lock(&self.info).party });
        s.write_all(format!("event: hello\ndata: {hello}\n\n").as_bytes())?;
        let n = &self.open[role as usize];
        if n.fetch_add(1, Relaxed) == 0 {
            (self.d.tell)(Event::Joined(role));
        }
        let out = self.feed(&mut s, role);
        n.fetch_sub(1, Relaxed);
        let _ = s.shutdown(Shutdown::Both);
        out
    }

    fn feed(&self, s: &mut TcpStream, role: Role) -> std::io::Result<()> {
        let key = {
            let k = lock(&self.keys);
            [&k.host, &k.guest, &k.card, &k.game].map(String::clone)
        };
        let mine = &key[role as usize];
        let (state, news_of) = match role {
            Role::Player => (&self.race, &self.race_news),
            _ => (&self.state, &self.news),
        };
        let mut sent = 0;
        loop {
            let news = {
                let st = lock(state);
                let wait = |x: &mut (u64, Arc<str>)| x.0 == sent && !self.stop.load(Relaxed);
                let (st, _) = news_of
                    .wait_timeout_while(st, Duration::from_secs(10), wait)
                    .unwrap_or_else(|e| e.into_inner());
                (st.0 != sent).then(|| (st.0, st.1.clone()))
            };
            if self.stop.load(Relaxed) || self.role(mine) != Some(role) {
                // kapandı ya da kod yenilendi
                return s.write_all(b"event: bye\ndata: {}\n\n");
            }
            match news {
                Some((n, text)) => {
                    sent = n;
                    s.write_all(format!("data: {text}\n\n").as_bytes())?;
                }
                None => s.write_all(b": \n\n")?, // bağlantı duruyor mu
            }
        }
    }

    /// Değişiklikleri izle; açık sayfa yokken seyrek bakar
    fn pump(&self) {
        let mut last: Option<(Value, Instant, u64, bool)> = None;
        while !self.stop.load(Relaxed) {
            let any = self.open.iter().any(|n| n.load(Relaxed) > 0);
            std::thread::sleep(Duration::from_millis(if any { 150 } else { 400 }));
            let (what, pos, playing) = self.look();
            // sarma: beklenen yerden belirgin sapma
            let due = match &last {
                None => true,
                Some((old, at, p, was)) => {
                    let expect = p + if *was { at.elapsed().as_millis() as u64 } else { 0 };
                    let drift = pos.abs_diff(expect) > 900;
                    *old != what || *was != playing || drift || at.elapsed() > Duration::from_secs(20)
                }
            };
            if !due {
                continue;
            }
            let mut full = what.clone();
            full["pos"] = json!(pos);
            full["play"] = json!(playing);
            last = Some((what, Instant::now(), pos, playing));
            let mut st = lock(&self.state);
            st.0 += 1;
            st.1 = Arc::from(full.to_string());
            drop(st);
            self.news.notify_all();
        }
    }

    /// (konum dışında kalan durum, konum ms, çalıyor mu)
    fn look(&self) -> (Value, u64, bool) {
        let st = self.d.player.status();
        let (now, next, repeat) = {
            let c = lock(&self.d.cont);
            let at = c.cur.map_or(0, |i| i + 1);
            let next: Vec<(usize, Track)> = c
                .queue
                .iter()
                .enumerate()
                .skip(at)
                .take(NEXT_MAX)
                .map(|(i, t)| (i, t.clone()))
                .collect();
            let now = c.cur.and_then(|i| c.queue.get(i)).cloned();
            let repeat = if c.repeat_one { 2 } else { u8::from(c.repeat_all) };
            (now, next, repeat)
        };
        let info = lock(&self.info).clone();
        let by = lock(&self.by);
        let mark = |t: &Track| {
            let mut v = brief(t);
            if let Some(n) = by.get(&t.id) {
                v["by"] = json!(n);
            }
            v
        };
        let list: Vec<Value> = next
            .iter()
            .map(|(i, t)| {
                let mut v = mark(t);
                v["i"] = json!(i);
                v
            })
            .collect();
        let volume = f32::from_bits(self.d.volume.load(Relaxed));
        let [r, g, b] = info.color;
        let what = json!({
            "now": now.as_ref().map(mark),
            "like": now.as_ref().is_some_and(|t| info.liked.contains(&t.id)),
            "next": list,
            "vol": (volume * 100.0).round(),
            "rep": repeat,
            "shuf": info.shuffle,
            "party": info.party,
            "color": format!("#{r:02x}{g:02x}{b:02x}"),
        });
        // parça yüklenirken de çalıyor görünsün ki düğme bir gidip bir gelmesin
        (what, st.pos.as_millis() as u64, st.active && !st.paused)
    }

    // ---------- arama ve listeler

    fn show(&self, tracks: Vec<Track>) -> Value {
        let out: Vec<Value> = tracks.iter().map(brief).collect();
        let mut seen = lock(&self.seen);
        for t in tracks {
            seen.retain(|s| s.id != t.id);
            seen.push_front(t);
        }
        seen.truncate(1500);
        json!({ "list": out })
    }

    /// Daha önce gösterdiğimiz ya da sıradaki parça
    fn known(&self, id: u64) -> Option<Track> {
        if let Some(t) = lock(&self.d.cont).queue.iter().find(|t| t.id == id) {
            return Some(t.clone());
        }
        lock(&self.seen).iter().find(|t| t.id == id).cloned()
    }

    fn search(&self, q: &str) -> Res<Value> {
        let q = q.trim();
        if q.chars().count() < 2 {
            return Ok(json!({ "list": [] }));
        }
        let link = q.starts_with("https://soundcloud.com/")
            || q.starts_with("https://on.soundcloud.com/")
            || q.starts_with("https://m.soundcloud.com/");
        let mut list = if link {
            self.d.sc.resolve(q)?.1
        } else {
            self.d.sc.search(q, 0)?
        };
        if lock(&self.info).hide_explicit {
            list.retain(|t| !t.is_explicit());
        }
        list.truncate(60);
        Ok(self.show(list))
    }

    /// Kumandanın listeleri diskten okunur: pencere uyurken de güncel
    fn lists(&self) -> Value {
        let mut out = vec![
            json!({ "id": "likes", "n": crate::local::load_likes().len() }),
            json!({ "id": "history", "n": crate::history::load().len() }),
        ];
        out.extend(
            crate::local::load_lists()
                .iter()
                .map(|l| json!({ "id": l.id.to_string(), "name": l.name, "n": l.tracks.len() })),
        );
        json!({ "lists": out })
    }

    fn list(&self, id: &str) -> Vec<Track> {
        let mut v = match id {
            "likes" => crate::local::load_likes(),
            "history" => crate::history::load(),
            id => {
                let id: u64 = id.parse().unwrap_or(0);
                let l = crate::local::load_lists().into_iter().find(|l| l.id == id);
                l.map(|l| crate::order::in_order(&l)).unwrap_or_default()
            }
        };
        v.truncate(500);
        v
    }

    fn lyrics(&self) -> Res<Value> {
        let t = {
            let c = lock(&self.d.cont);
            c.cur.and_then(|i| c.queue.get(i)).cloned()
        };
        let Some(t) = t else { return Ok(json!({ "id": 0 })) };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let s = crate::lyrics::load(&self.d.sc, &t, now.map_or(0, |d| d.as_secs() as i64))?;
        let Some(l) = s.lyrics.as_ref().filter(|l| !l.instrumental) else {
            return Ok(json!({ "id": t.id, "none": true }));
        };
        let to = if crate::i18n::en() { "en" } else { "tr" };
        let of = s.translated.as_ref().filter(|x| {
            let texts = l.lines.iter().map(|x| x.text.as_str());
            lock(&self.info).translate && x.of == crate::translate::key(texts, to)
        });
        let lines: Vec<Value> = l
            .lines
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let low = of.and_then(|o| o.lines.get(i)).filter(|t| !t.is_empty());
                json!({ "ms": s.track_ms(x.ms), "t": x.text, "tr": low })
            })
            .collect();
        Ok(json!({ "id": t.id, "timed": l.synced, "lines": lines }))
    }

    // ---------- bilmece yarışı

    fn race_work(&self, d: RaceDo) -> Res<Value> {
        let came = Instant::now();
        let mut all = lock(&self.players);
        let known = all.iter().position(|t| same(t, &d.token));
        match d.c.as_str() {
            "join" => {
                if d.token.len() < 8 || d.token.len() > 64 {
                    return Err("adres bozuk".into());
                }
                let i = match known {
                    Some(i) => i,
                    None if all.len() >= PLAYERS => {
                        return Err(t!("Yarış dolu", "The game is full").to_owned());
                    }
                    None => {
                        all.push(d.token);
                        all.len() - 1
                    }
                };
                drop(all);
                let id = i as u32 + 1;
                (self.d.tell)(Event::Player {
                    id,
                    name: clean_name(&d.name),
                });
                Ok(json!({ "id": id }))
            }
            "answer" => {
                let id = known.ok_or("önce katıl")? as u32 + 1;
                drop(all);
                let (q, k) = (d.q, d.k);
                (self.d.tell)(Event::Answer { id, q, k, at: came });
                Ok(json!({ "ok": true }))
            }
            _ => Err("bilinmeyen iş".into()),
        }
    }

    // ---------- işler

    fn work(&self, role: Role, from: IpAddr, d: Do) -> Res<Value> {
        let ok = Ok(json!({ "ok": true }));
        if role == Role::Guest {
            return match d.c.as_str() {
                "add" => self.guest_adds(from, &d),
                _ => Err("yetki yok".into()),
            };
        }
        let run = |c: Cmd| (self.d.run)(c);
        match d.c.as_str() {
            "toggle" => {
                // açılışta geri gelen sıra: pencere uyuyorsa parçayı devam ettirici başlatır
                let first = {
                    let c = lock(&self.d.cont);
                    let asleep = c.ui_alive.elapsed() > Duration::from_secs(2);
                    let idle = asleep && !self.d.player.status().active;
                    c.cur.filter(|_| idle).and_then(|i| Some((i, c.queue.get(i)?.id)))
                };
                match first {
                    Some((at, id)) => self.go(Go::Jump { at, id }),
                    None => run(Cmd::Toggle),
                }
            }
            "next" => run(Cmd::Next),
            "prev" => run(Cmd::Prev),
            "seek" => {
                let ms = if d.v.is_finite() { d.v.max(0.0) } else { 0.0 };
                self.d.player.seek(Duration::from_millis(ms as u64));
            }
            "volume" => run(Cmd::Volume((d.v as f32 / 100.0).clamp(0.0, 1.0))),
            "like" => self.like(d.id)?,
            "jump" => self.go(Go::Jump { at: d.i, id: d.id }),
            "remove" => self.edit(Edit::Remove { at: d.i, id: d.id }),
            "move" => self.edit(Edit::Move {
                from: d.i,
                to: d.to,
                id: d.id,
            }),
            "add" | "after" | "now" => {
                let t = self.track(d.id)?;
                let title = t.title().to_owned();
                self.add(&d.c, t);
                return Ok(json!({ "ok": true, "t": title }));
            }
            "play" => {
                let mut list = self.list(&d.list);
                list.retain(Track::is_playable);
                let i = list.iter().position(|t| t.id == d.id);
                if lock(&self.info).shuffle && list.len() > 1 {
                    let first = i.map(|i| list.remove(i));
                    let mut rng = Instant::now().elapsed().as_nanos() as u64 ^ d.id ^ list.len() as u64 | 1;
                    rng ^= crate::stats::local_now().to_bits();
                    crate::util::shuffle(&mut list, &mut rng);
                    list.splice(0..0, first);
                    self.replace(list, 0)?;
                } else {
                    self.replace(list, i.unwrap_or(0))?;
                }
            }
            "shuffle" => {
                lock(&self.info).shuffle = d.v > 0.0;
                (self.d.tell)(Event::Shuffle(d.v > 0.0));
            }
            "repeat" => {
                let mode = (d.v as u8).min(2);
                {
                    let mut c = lock(&self.d.cont);
                    c.repeat_all = mode == 1;
                    c.repeat_one = mode == 2;
                }
                (self.d.tell)(Event::Repeat(mode));
            }
            _ => return Err("bilinmeyen iş".into()),
        }
        ok
    }

    fn track(&self, id: u64) -> Res<Track> {
        let t = match self.known(id) {
            Some(t) => t,
            None => self.d.sc.track_by_id(id)?,
        };
        match t.note() {
            Some(why) if !t.is_playable() => Err(why.to_owned()),
            _ => Ok(t),
        }
    }

    fn like(&self, id: u64) -> Res<()> {
        let t = self.known(id).ok_or("parça yok")?;
        {
            // pencere uyuyorsa kalp yine de hemen değişsin
            let mut info = lock(&self.info);
            let liked = Arc::make_mut(&mut info.liked);
            if !liked.remove(&id) {
                liked.insert(id);
            }
        }
        (self.d.tell)(Event::Like(Box::new(t)));
        Ok(())
    }

    fn go(&self, g: Go) {
        lock(&self.d.cont).go.push(g);
        (self.d.wake)();
    }

    fn edit(&self, e: Edit) {
        continuer::edit(&self.d.cont, &self.d.player, e);
        (self.d.wake)();
    }

    fn replace(&self, list: Vec<Track>, i: usize) -> Res<()> {
        let id = list.get(i).map(|t| t.id).ok_or("liste boş")?;
        self.edit(Edit::Replace(list));
        self.go(Go::Jump { at: i, id });
        Ok(())
    }

    /// "add" sona, "after" çalanın ardına, "now" hemen
    fn add(&self, how: &str, t: Track) {
        let (cur, len) = {
            let c = lock(&self.d.cont);
            (c.cur, c.queue.len())
        };
        let at = match how {
            "add" => len,
            _ => cur.map_or(0, |c| c + 1).min(len),
        };
        let id = t.id;
        self.edit(Edit::Insert { at, tracks: vec![t] });
        if how == "now" || self.idle() {
            self.go(Go::Jump { at, id });
        }
    }

    /// Hiçbir şey çalmıyor (duraklatılmış da değil)
    fn idle(&self) -> bool {
        !self.d.player.status().active && lock(&self.d.cont).cur.is_none()
    }

    fn guest_adds(&self, from: IpAddr, d: &Do) -> Res<Value> {
        let t = self.track(d.id)?;
        let name = clean_name(&d.name);
        let ahead: Vec<u64> = {
            let c = lock(&self.d.cont);
            c.queue
                .iter()
                .skip(c.cur.map_or(0, |i| i + 1))
                .map(|t| t.id)
                .collect()
        };
        if ahead.contains(&t.id) {
            return Err(t!("Bu şarkı zaten sırada", "That song is already in the queue").into());
        }
        {
            let mut a = lock(&self.adders);
            let a = a.entry(from).or_default();
            if a.last.is_some_and(|l| l.elapsed() < GUEST_EVERY) {
                return Err(t!(
                    "Biraz yavaş, hemen ardından yine dene",
                    "Slow down a little and try again"
                )
                .into());
            }
            a.ids.retain(|id| ahead.contains(id));
            if a.ids.len() >= GUEST_WAITING {
                return Err(tf!(
                    "Sırada {} şarkın var; biri çalsın, yenisini ekle",
                    "You already have {} songs waiting; add more once one has played",
                    GUEST_WAITING
                ));
            }
            a.last = Some(Instant::now());
            a.ids.push(t.id);
        }
        // misafirlerinkiler kendi aralarında sırayla, ev sahibinin listesinden önce
        let (at, place) = {
            let by = lock(&self.by);
            let c = lock(&self.d.cont);
            let start = c.cur.map_or(0, |i| i + 1).min(c.queue.len());
            let n = c.queue[start..]
                .iter()
                .take_while(|t| by.contains_key(&t.id))
                .count();
            (start + n, n + 1)
        };
        {
            let mut by = lock(&self.by);
            if by.len() > 2000 {
                by.retain(|id, _| ahead.contains(id));
            }
            by.insert(t.id, name.clone());
        }
        let (id, title) = (t.id, t.title().to_owned());
        let idle = !self.d.player.status().active;
        self.edit(Edit::Insert { at, tracks: vec![t] });
        if idle {
            self.go(Go::Jump { at, id });
        }
        (self.d.tell)(Event::Added {
            title: title.clone(),
            by: name,
        });
        Ok(json!({ "ok": true, "t": title, "place": place }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_nearby_visitors() {
        let ip = |s: &str| near(s.parse().unwrap());
        for s in [
            "127.0.0.1",
            "192.168.1.7",
            "10.0.0.3",
            "172.20.10.2",
            "100.101.5.1",
            "26.3.2.1",
            "::1",
        ] {
            assert!(ip(s), "{s}");
        }
        for s in ["8.8.8.8", "172.32.0.1", "100.128.0.1", "2a00:1450::1"] {
            assert!(!ip(s), "{s}");
        }
        assert!(by_address("192.168.1.34:47631") && by_address("localhost:1") && by_address("10.0.0.2"));
        assert!(!by_address("evil.example:47631") && !by_address("") && !by_address("192.168.1.34.evil.com"));
    }

    #[test]
    fn keys_are_long_and_never_empty() {
        let mut none = Keys::default();
        assert!(none.fill() && !none.fill());
        // eski sürümden kalan kayıtta yalnızca eksik olan eklenir
        let mut old = none.clone();
        old.game.clear();
        assert!(old.fill() && old.host == none.host && old.game != none.game);
        let (a, b) = (Keys::fresh(), Keys::fresh());
        assert!(!a.clone().fill() && a.host != a.guest && a.guest != a.card && a != b);
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("ab", "abc") && !same("", ""));
    }

    #[test]
    fn addresses_and_names_are_cleaned() {
        assert_eq!(unescape("a%20b+c%C5%9F"), "a b cş");
        assert_eq!(unescape("%zz%4"), "%zz%4");
        assert_eq!(clean_name("  Ayşe\n\u{7} "), "Ayşe");
        assert_eq!(clean_name(&"x".repeat(90)).len(), 20);
        assert!(!clean_name(" ").is_empty());
    }
}
