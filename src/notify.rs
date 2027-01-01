//! Rust, notify.rs, sistem bildirimleri — parça değişince ve takip edilenler yeni parça paylaşınca. Windows'ta WinRT
//! bildirimi, Linux'ta notify-send. Kendi thread'inde çalışır; bildirim gösterilemezse sessizce vazgeçer.

use crate::sc::{Sc, Track};
use crate::util::iso_to_unix;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Parça bildirimi bu kadar sonra bildirim merkezinden de kalkar
const TRACK_LIFE: Duration = Duration::from_secs(9);
/// Takip edilenler bu sıklıkta denetlenir; ilk denetim açılıştan biraz sonra
const NEWS_EVERY: Duration = Duration::from_secs(45 * 60);
const NEWS_FIRST: Duration = Duration::from_secs(100);

/// Bildirime tıklanınca yapılacak iş
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Click {
    /// pencereyi öne getir
    Window,
    /// pencereyi öne getir, Akış'ı aç
    Feed,
    /// pencereyi öne getir, tanınan şarkıları göster
    Ears,
}

enum Job {
    Track(Box<Track>),
    News(Vec<Track>),
    /// yeni yıla girildi
    NewYear(i64),
    /// kısa bir haber: odak turu bitti… (etiket, başlık, metin)
    Say(&'static str, String, String),
    /// "bu çalan ne": başlık, metin, kapağı gösterilecek şarkı
    Heard(String, String, Option<Box<Track>>),
}

struct Note {
    title: String,
    body: String,
    image: Option<PathBuf>,
    /// aynı etiketli yeni bildirim öncekinin yerine geçer
    tag: &'static str,
    click: Click,
}

#[derive(Clone)]
pub struct Notifier {
    tx: Sender<Job>,
    news: Arc<Mutex<News>>,
}

/// Yeni parça denetiminin ortak durumu
#[derive(Default)]
struct News {
    on: bool,
    artists: Vec<u64>,
    seen: Seen,
}

/// Daha önce görülenler (news.json)
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Seen {
    ids: Vec<u64>,
    /// bu parçalar toplanırken takip edilen sanatçılar: sonradan takip edilenin eski parçaları "yeni" sayılmasın
    artists: Vec<u64>,
}

/// En çok bu kadar parça hatırlanır
const SEEN_MAX: usize = 4000;
/// Bundan eski parça ilk kez görülse de haber değildir
const NEWS_AGE: i64 = 45 * 86_400;

impl Seen {
    /// Listedeki yeni parçaları ver; bütün liste artık görülmüş sayılır
    fn take_new(&mut self, list: &[Track], artists: &[u64], now: i64) -> Vec<Track> {
        let known: HashSet<u64> = self.ids.iter().copied().collect();
        let fresh: Vec<Track> = list
            .iter()
            .filter(|t| !known.contains(&t.id) && t.is_playable())
            .filter(|t| t.artist_id().is_some_and(|a| self.artists.contains(&a)))
            .filter(|t| posted(t) > now - NEWS_AGE)
            .cloned()
            .collect();
        let mut ids: Vec<u64> = list.iter().map(|t| t.id).filter(|i| !known.contains(i)).collect();
        ids.append(&mut self.ids);
        ids.truncate(SEEN_MAX);
        self.ids = ids;
        self.artists = artists.to_vec();
        self.save();
        fresh
    }

    fn path() -> Option<PathBuf> {
        crate::session::config_dir().map(|d| d.join("news.json"))
    }

    fn load() -> Self {
        let read = |p: PathBuf| serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok();
        Self::path().and_then(read).unwrap_or_default()
    }

    fn save(&self) {
        if let (Some(p), Ok(body)) = (Self::path(), serde_json::to_string(self)) {
            let _ = std::fs::write(p, body);
        }
    }
}

fn posted(t: &Track) -> i64 {
    t.created_at.as_deref().and_then(iso_to_unix).unwrap_or(0)
}

fn now_unix() -> i64 {
    let d = SystemTime::now().duration_since(UNIX_EPOCH);
    d.map_or(0, |d| d.as_secs() as i64)
}

impl Notifier {
    pub fn new(sc: Arc<Sc>, on_click: impl Fn(Click) + Send + Sync + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let news = Arc::new(Mutex::new(News {
            seen: Seen::load(),
            ..Default::default()
        }));
        let s = sc.clone();
        let _ = std::thread::Builder::new()
            .name("notify".into())
            .spawn(move || run(rx, s, Arc::new(on_click)));
        let n = Self { tx, news };
        let watcher = n.clone();
        let _ = std::thread::Builder::new()
            .name("news".into())
            .spawn(move || watcher.watch_news(sc));
        n
    }

    pub fn track(&self, t: &Track) {
        let _ = self.tx.send(Job::Track(Box::new(t.clone())));
    }

    pub fn new_year(&self, year: i64) {
        let _ = self.tx.send(Job::NewYear(year));
    }

    /// Aynı etiketli yeni haber öncekinin yerine geçer
    pub fn say(&self, tag: &'static str, title: &str, body: &str) {
        let _ = self.tx.send(Job::Say(tag, title.to_owned(), body.to_owned()));
    }

    pub fn heard(&self, title: &str, body: &str, track: Option<&Track>) {
        let track = track.map(|t| Box::new(t.clone()));
        let _ = self.tx.send(Job::Heard(title.to_owned(), body.to_owned(), track));
    }

    /// Denetlenecek sanatçılar (boş ya da kapalıysa istek atılmaz)
    pub fn set_news(&self, on: bool, artists: Vec<u64>) {
        let mut n = self.news.lock().unwrap();
        n.on = on;
        n.artists = artists;
    }

    /// Ana sayfada görülen yeni parçalar sonradan ayrıca bildirilmesin
    pub fn mark_seen(&self, list: &[Track]) {
        let mut n = self.news.lock().unwrap();
        let artists = n.artists.clone();
        n.seen.take_new(list, &artists, 0);
    }

    fn watch_news(&self, sc: Arc<Sc>) {
        std::thread::sleep(NEWS_FIRST);
        loop {
            let ids = {
                let n = self.news.lock().unwrap();
                n.on.then(|| n.artists.clone()).unwrap_or_default()
            };
            if !ids.is_empty() {
                if let Ok(list) = sc.feed_of(&ids) {
                    let fresh = self.news.lock().unwrap().seen.take_new(&list, &ids, now_unix());
                    if !fresh.is_empty() {
                        let _ = self.tx.send(Job::News(fresh));
                    }
                }
            }
            std::thread::sleep(NEWS_EVERY);
        }
    }
}

/// (başlık, metin)
fn news_text(list: &[Track]) -> (String, String) {
    if let [t] = list {
        return (
            tf!("{} yeni bir parça paylaştı", "{} posted a new track", t.artist()),
            t.title().to_owned(),
        );
    }
    let mut names: Vec<&str> = Vec::new();
    for t in list {
        if !names.contains(&t.artist()) {
            names.push(t.artist());
        }
    }
    let more = names.len().saturating_sub(3);
    names.truncate(3);
    let mut body = names.join(", ");
    if more > 0 {
        body += &tf!(" ve {} kişi daha", " and {} more", more);
    }
    let title = tf!(
        "Takip ettiklerinden {} yeni parça",
        "{} new tracks from artists you follow",
        list.len()
    );
    (title, body)
}

fn run(rx: Receiver<Job>, sc: Arc<Sc>, click: Arc<dyn Fn(Click) + Send + Sync>) {
    let mut screen = imp::Screen::new(click);
    let mut showing_track = false;
    loop {
        let job = if showing_track {
            match rx.recv_timeout(TRACK_LIFE) {
                Ok(j) => j,
                Err(RecvTimeoutError::Timeout) => {
                    screen.remove("track");
                    showing_track = false;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(j) => j,
                Err(_) => return,
            }
        };
        // hızlı geçilen parçalarda yalnızca sonuncusu gösterilir
        let job = rx.try_iter().last().unwrap_or(job);
        match job {
            Job::Track(t) => {
                screen.show(Note {
                    title: t.title().to_owned(),
                    body: t.artist().to_owned(),
                    image: cover(&sc, &t),
                    tag: "track",
                    click: Click::Window,
                });
                showing_track = true;
            }
            Job::News(list) => {
                let (title, body) = news_text(&list);
                screen.show(Note {
                    title,
                    body,
                    image: list.first().and_then(|t| cover(&sc, t)),
                    tag: "news",
                    click: Click::Feed,
                });
            }
            Job::Say(tag, title, body) => screen.show(Note {
                title,
                body,
                image: None,
                tag,
                click: Click::Window,
            }),
            Job::Heard(title, body, track) => screen.show(Note {
                title,
                body,
                image: track.and_then(|t| cover(&sc, &t)),
                tag: "ears",
                click: Click::Ears,
            }),
            Job::NewYear(year) => screen.show(Note {
                title: t!("Mutlu yıllar!", "Happy New Year!").to_owned(),
                body: tf!(
                    "{} geldi. Havai fişekler RustCloud'da seni bekliyor.",
                    "{} is here. The fireworks are waiting for you in RustCloud.",
                    year
                ),
                image: None,
                tag: "newyear",
                click: Click::Window,
            }),
        }
    }
}

/// Kapağı diske indir: bildirim yalnızca yerel dosya gösterebilir
fn cover(sc: &Sc, t: &Track) -> Option<PathBuf> {
    let dir = crate::cache::dir()?.with_file_name("notify");
    let file = dir.join(format!("{}.jpg", t.id));
    if file.exists() {
        return Some(file);
    }
    let bytes = sc.get_bytes(&t.art_url("t300x300")?).ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    trim(&dir, 40);
    std::fs::write(&file, bytes).ok()?;
    Some(file)
}

/// Klasörde en çok `keep` dosya kalsın (en eskiler silinir)
fn trim(dir: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut all: Vec<_> = rd
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    all.sort();
    let extra = all.len().saturating_sub(keep);
    for (_, p) in all.into_iter().take(extra) {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&apos;",
            // XML'de yasak denetim karakterleri bildirimi bozar
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// "C:\Kullanıcı\a b.jpg" → "file:///C:/Kullan%C4%B1c%C4%B1/a%20b.jpg"
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn file_url(p: &str) -> String {
    let mut out = String::from("file:///");
    for b in p.replace('\\', "/").trim_start_matches('/').bytes() {
        if b.is_ascii_alphanumeric() || b"/:._-~".contains(&b) {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
    }
    out
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn toast_xml(n: &Note) -> String {
    let img = n.image.as_ref().map_or(String::new(), |p| {
        let url = escape(&file_url(&p.to_string_lossy()));
        format!(r#"<image placement="appLogoOverride" src="{url}"/>"#)
    });
    format!(
        r#"<toast><visual><binding template="ToastGeneric"><text hint-maxLines="1">{}</text><text>{}</text>{img}</binding></visual><audio silent="true"/></toast>"#,
        escape(&n.title),
        escape(&n.body)
    )
}

#[cfg(windows)]
mod imp {
    use super::{toast_xml, Click, Note};
    use std::collections::HashMap;
    use std::sync::Arc;
    use windows::core::{w, IInspectable, Result, HSTRING};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

    /// Bildirimlerin sahibi olarak Windows'a tanıtılan ad
    const APP_ID: &str = "pirtik.RustCloud";
    const GROUP: &str = "rustcloud";

    pub struct Screen {
        click: Arc<dyn Fn(Click) + Send + Sync>,
        ready: bool,
        /// tıklama olayı gelsin diye gösterilenler elde tutulur
        live: HashMap<&'static str, ToastNotification>,
    }

    /// Kurulum yapılmayan uygulama için kimlik kaydı: HKCU\Software\Classes\AppUserModelId
    fn register() -> Result<()> {
        let mut key = HKEY::default();
        let path = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{APP_ID}"));
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &path,
                0,
                w!(""),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
            .ok()?;
        }
        let set = |name, value: &str| {
            let bytes: Vec<u8> = value
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect();
            unsafe { RegSetValueExW(key, name, 0, REG_SZ, Some(&bytes)) }.ok()
        };
        let done = set(w!("DisplayName"), "RustCloud").and_then(|()| match icon_file() {
            Some(p) => set(w!("IconUri"), &p),
            None => Ok(()),
        });
        unsafe {
            let _ = RegCloseKey(key);
        }
        done
    }

    fn icon_file() -> Option<String> {
        let p = crate::session::config_dir()?.join("icon.png");
        if !p.exists() {
            std::fs::create_dir_all(p.parent()?).ok()?;
            std::fs::write(&p, include_bytes!("../assets/icon-256.png")).ok()?;
        }
        Some(p.to_string_lossy().into_owned())
    }

    impl Screen {
        pub fn new(click: Arc<dyn Fn(Click) + Send + Sync>) -> Self {
            Self {
                click,
                ready: false,
                live: HashMap::new(),
            }
        }

        pub fn show(&mut self, n: Note) {
            if !self.ready {
                self.ready = register().is_ok();
            }
            let _ = self.try_show(&n);
        }

        fn try_show(&mut self, n: &Note) -> Result<()> {
            let xml = XmlDocument::new()?;
            xml.LoadXml(&HSTRING::from(toast_xml(n)))?;
            let toast = ToastNotification::CreateToastNotification(&xml)?;
            toast.SetTag(&HSTRING::from(n.tag))?;
            toast.SetGroup(&HSTRING::from(GROUP))?;
            let (click, what) = (self.click.clone(), n.click);
            toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                move |_, _| {
                    click(what);
                    Ok(())
                },
            ))?;
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)?;
            self.live.insert(n.tag, toast);
            Ok(())
        }

        /// Bildirim merkezinden kaldır
        pub fn remove(&mut self, tag: &'static str) {
            self.live.remove(tag);
            if let Ok(h) = ToastNotificationManager::History() {
                let _ = h.RemoveGroupedTagWithId(
                    &HSTRING::from(tag),
                    &HSTRING::from(GROUP),
                    &HSTRING::from(APP_ID),
                );
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Click, Note};
    use std::process::{Command, Stdio};
    use std::sync::Arc;

    pub struct Screen;

    impl Screen {
        pub fn new(_click: Arc<dyn Fn(Click) + Send + Sync>) -> Self {
            Self
        }

        /// notify-send kurulu değilse hiçbir şey olmaz
        pub fn show(&mut self, n: Note) {
            let _ = n.click;
            let mut c = Command::new("notify-send");
            c.args(["-a", "RustCloud", "-t", "6000"]);
            c.arg("-h").arg(format!(
                "string:x-canonical-private-synchronous:rustcloud-{}",
                n.tag
            ));
            if let Some(p) = &n.image {
                c.arg("-i").arg(p);
            }
            c.arg("--").arg(&n.title).arg(&n.body);
            let _ = c.stdout(Stdio::null()).stderr(Stdio::null()).status();
        }

        pub fn remove(&mut self, _tag: &'static str) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u64, by: &str, at: &str) -> Track {
        serde_json::from_str(&format!(
            r#"{{"id":{id},"title":"p{id}","created_at":"{at}","user":{{"id":1,"username":"{by}"}},"policy":"ALLOW",
            "media":{{"transcodings":[{{"url":"https://x/y","preset":"mp3","duration":1000,"snipped":false,
            "format":{{"protocol":"progressive","mime_type":"audio/mpeg"}},"quality":"sq"}}]}}}}"#
        ))
        .unwrap()
    }

    #[test]
    fn xml_survives_odd_titles() {
        let n = Note {
            title: "a < b & \"c\" 'd'\u{1}".into(),
            body: "夜 <3".into(),
            image: Some(PathBuf::from("C:\\Kullanıcı\\a b.jpg")),
            tag: "track",
            click: Click::Window,
        };
        let x = toast_xml(&n);
        assert!(x.contains("a &lt; b &amp; &quot;c&quot; &apos;d&apos; </text>"));
        assert!(x.contains("夜 &lt;3"));
        assert!(x.contains(r#"src="file:///C:/Kullan%C4%B1c%C4%B1/a%20b.jpg""#));
    }

    #[test]
    fn news_wording() {
        crate::i18n::apply(crate::i18n::LangPref::Turkish);
        let day = "2026-12-01T10:00:00Z";
        let one = [t(1, "Defne", day)];
        assert_eq!(
            news_text(&one),
            ("Defne yeni bir parça paylaştı".into(), "p1".into())
        );
        let many: Vec<Track> = ["A", "B", "A", "C", "D", "E"]
            .iter()
            .enumerate()
            .map(|(i, n)| t(i as u64, n, day))
            .collect();
        let (title, body) = news_text(&many);
        assert_eq!(title, "Takip ettiklerinden 6 yeni parça");
        assert_eq!(body, "A, B, C ve 2 kişi daha");
    }

    #[test]
    fn only_unseen_tracks_of_known_artists_are_news() {
        let day = "2026-12-20T10:00:00Z";
        let now = iso_to_unix(day).unwrap() + 3600;
        let ids = |v: Vec<Track>| v.iter().map(|t| t.id).collect::<Vec<_>>();
        let mut s = Seen::default();
        // ilk denetim: elde ne varsa eski sayılır
        assert!(ids(s.take_new(&[t(1, "A", day), t(2, "A", day)], &[1], now)).is_empty());
        assert_eq!(ids(s.take_new(&[t(3, "A", day), t(1, "A", day)], &[1], now)), [3]);
        assert!(ids(s.take_new(&[t(3, "A", day)], &[1], now)).is_empty());
        // yıllar önceki parça listeye sonradan girse de haber değil
        assert!(ids(s.take_new(&[t(4, "A", "2021-01-01T00:00:00Z")], &[1], now)).is_empty());
        // yeni takip edilenin (7) parçaları ilk denetimde haber değil
        let of = |id: u64, a: u64| {
            let mut x = t(id, "B", day);
            x.user.as_mut().unwrap().id = Some(a);
            x
        };
        assert!(ids(s.take_new(&[of(9, 7)], &[1, 7], now)).is_empty());
        assert_eq!(ids(s.take_new(&[of(10, 7), of(9, 7)], &[1, 7], now)), [10]);
    }
}
