//! Rust, files.rs, bilgisayardaki ses dosyaların — klasörleri tarar, etiketleri, kapakları ve dalga formunu çıkarır.
//! Her dosya, SoundCloud parçalarıyla aynı listelerde durabilen bir Track olur: akışı "file" protokolüdür, kapağı ve
//! dalga formu da bilgisayardan gelir (sc.rs bu adresleri internete sormaz).

use crate::audio::{self, Tags};
use crate::sc::{Format, Media, Publisher, Res, Sc, Track, Transcoding, User};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

/// Dosyaların kimliğinde en üst bit yanar; SoundCloud numaraları oraya hiç ulaşmaz
const FILE_BIT: u64 = 1 << 63;
pub const PROTOCOL: &str = "file";
/// Bilgisayardaki resmin adresi böyle başlar
pub const ART: &str = "file://";
/// Dalga formu bu dosyadan hesaplanacak demek
pub const WAVE: &str = "wave://";

const EXTS: [&str; 11] = [
    "mp3", "flac", "m4a", "m4b", "mp4", "aac", "ogg", "oga", "wav", "aif", "aiff",
];
const COVER_NAMES: [&str; 5] = ["cover", "folder", "front", "album", "albumart"];
const COVER_EXTS: [&str; 3] = ["jpg", "jpeg", "png"];
/// Bir taramada en çok bu kadar dosya
const FILES_MAX: usize = 50_000;
const DEPTH_MAX: usize = 16;
/// Belleğe alınabilecek en büyük dosya
const SIZE_MAX: u64 = 1 << 30;
/// Kapağın kenarı en çok bu kadar piksel
const COVER_PX: u32 = 600;

pub fn is_file(id: u64) -> bool {
    id & FILE_BIT != 0
}

/// Uzantısına göre çalabileceğimiz bir ses dosyası mı
pub fn is_audio(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

fn fnv(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

fn id_of(p: &Path) -> u64 {
    let s = p.to_string_lossy();
    // Windows'ta aynı dosyanın adı farklı yazılabilir
    let s = if cfg!(windows) {
        s.replace('/', "\\").to_lowercase()
    } else {
        s.into_owned()
    };
    fnv(s.bytes()) | FILE_BIT
}

// ---------------------------------------------------------------- raf

/// Taranmış bir dosya
#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub path: PathBuf,
    size: u64,
    modified: u64,
    #[serde(default)]
    pub album: String,
    /// albümün sanatçısı; boşsa parçanınki
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    disc: u32,
    #[serde(default)]
    no: u32,
    pub track: Track,
}

/// Eklenen klasörler, tek tek eklenen dosyalar ve bulunanlar (files.json)
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub roots: Vec<PathBuf>,
    pub loose: Vec<PathBuf>,
    pub items: Vec<Item>,
}

/// Taramanın gidişi; arayüz okur, iptal edebilir
#[derive(Default)]
pub struct Scan {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    /// açılamayan dosya sayısı
    pub bad: AtomicUsize,
    pub cancel: AtomicBool,
}

fn shelf_file() -> Option<PathBuf> {
    crate::session::config_dir().map(|d| d.join("files.json"))
}

impl Shelf {
    pub fn load() -> Self {
        let read = |p: PathBuf| serde_json::from_str::<Shelf>(&std::fs::read_to_string(p).ok()?).ok();
        let s = shelf_file().and_then(read).unwrap_or_default();
        s.tell();
        s
    }

    pub fn save(&self) {
        let Some(p) = shelf_file() else { return };
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(body) = serde_json::to_string(self) {
            // yarım kalırsa eskisi bozulmasın
            let tmp = p.with_extension("tmp");
            if std::fs::write(&tmp, body).is_ok() {
                let _ = std::fs::rename(&tmp, &p);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty() && self.loose.is_empty()
    }

    pub fn tracks(&self) -> Vec<Track> {
        self.items.iter().map(|i| i.track.clone()).collect()
    }

    /// Klasörleri ve dosyaları ekle; zaten içinde olanlar atlanır. Bir şey değiştiyse true
    pub fn add(&mut self, paths: &[PathBuf]) -> bool {
        let mut changed = false;
        for p in paths {
            let inside = self.roots.iter().any(|r| p.starts_with(r));
            if p.is_dir() {
                if !inside {
                    // yeni klasör eskilerini kapsıyorsa onların yerine geçer
                    self.roots.retain(|r| !r.starts_with(p));
                    self.loose.retain(|f| !f.starts_with(p));
                    self.roots.push(p.clone());
                    changed = true;
                }
            } else if is_audio(p) && !inside && !self.loose.contains(p) {
                self.loose.push(p.clone());
                changed = true;
            }
        }
        changed
    }

    /// Klasörü (ya da `None` ile tek tek eklenenleri) raftan kaldır; dosyalara dokunulmaz
    pub fn forget(&mut self, root: Option<&Path>) {
        match root {
            Some(r) => {
                self.roots.retain(|x| x != r);
                self.items.retain(|i| !i.path.starts_with(r));
            }
            None => {
                let loose: HashSet<PathBuf> = self.loose.drain(..).collect();
                self.items.retain(|i| !loose.contains(&i.path));
            }
        }
    }

    /// Bu klasörden kaç dosya var
    pub fn count_in(&self, root: &Path) -> usize {
        self.items.iter().filter(|i| i.path.starts_with(root)).count()
    }

    /// Kimliğinden bulunabilsinler
    pub fn tell(&self) {
        let mut b = book();
        for i in &self.items {
            b.insert(i.track.id, i.track.clone());
        }
    }

    /// Albümler: (ad, sanatçı, kapak, parçalar), en az iki parçalı olanlar
    pub fn albums(&self) -> Vec<Album> {
        let mut out: Vec<Album> = Vec::new();
        let mut at: HashMap<(String, String), usize> = HashMap::new();
        for i in self.items.iter().filter(|i| !i.album.is_empty()) {
            let key = (i.album.to_lowercase(), i.by.to_lowercase());
            let k = *at.entry(key).or_insert_with(|| {
                out.push(Album {
                    name: i.album.clone(),
                    by: i.by.clone(),
                    art: None,
                    tracks: Vec::new(),
                });
                out.len() - 1
            });
            let a = &mut out[k];
            a.art = a.art.take().or_else(|| i.track.artwork_url.clone());
            a.tracks.push(i.track.clone());
        }
        out.retain(|a| a.tracks.len() > 1);
        out
    }
}

#[derive(Clone)]
pub struct Album {
    pub name: String,
    pub by: String,
    pub art: Option<String>,
    pub tracks: Vec<Track>,
}

// ---------------------------------------------------------------- tarama

struct Seen {
    path: PathBuf,
    size: u64,
    modified: u64,
}

fn seen(path: PathBuf) -> Option<Seen> {
    // Unicode olmayan ad kayda yazılamaz
    path.to_str()?;
    let m = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(Seen {
        path,
        size: m.len(),
        modified: t.as_secs(),
    })
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Seen>, cancel: &AtomicBool) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    for e in list.flatten() {
        if out.len() >= FILES_MAX || cancel.load(Relaxed) {
            return;
        }
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name.starts_with('$') {
            continue;
        }
        // simgesel bağlantılar izlenmez: döngüye girilmesin
        match e.file_type() {
            Ok(t) if t.is_dir() && depth < DEPTH_MAX => walk(&e.path(), depth + 1, out, cancel),
            Ok(t) if t.is_file() && is_audio(&e.path()) => out.extend(seen(e.path())),
            _ => {}
        }
    }
}

/// Çözücü bir dosyada uygulamayı düşürürse her açılışta yeniden düşülmesin: o an okunanın yolu diskte durur,
/// aynı dosyada iki kez kalındıysa o dosya artık atlanır
struct Watch {
    now: Option<(PathBuf, std::fs::File)>,
    /// geçen sefer yarıda kalınan dosya ve kaçıncı kez
    last: (String, u32),
    skip: Vec<String>,
}

impl Watch {
    fn start() -> Self {
        let mut w = Self {
            now: None,
            last: Default::default(),
            skip: Vec::new(),
        };
        let Some(dir) = crate::session::config_dir() else {
            return w;
        };
        let (now, skip) = (dir.join("scan.now"), dir.join("scan.skip"));
        let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
        w.skip = read(&skip).lines().map(str::to_owned).collect();
        if let Some((n, key)) = read(&now).split_once(' ') {
            w.last = (key.to_owned(), n.parse().unwrap_or(0));
            if w.last.1 >= 2 {
                w.skip.push(key.to_owned());
                let _ = std::fs::write(&skip, w.skip.join("\n"));
            }
        }
        w.now = std::fs::File::create(&now).ok().map(|f| (now, f));
        w
    }

    /// Bu dosyaya geçiliyor; atlanması gerekiyorsa false
    fn enter(&mut self, s: &Seen) -> bool {
        // dosya değişirse yeniden denenir
        let key = format!("{} {}", s.modified, s.path.to_string_lossy());
        if self.skip.contains(&key) {
            return false;
        }
        let n = if key == self.last.0 { self.last.1 + 1 } else { 1 };
        if let Some((_, f)) = &mut self.now {
            let _ = f
                .rewind()
                .and_then(|_| f.write_all(format!("{n} {key}").as_bytes()))
                .and_then(|_| f.stream_position())
                .and_then(|n| f.set_len(n));
        }
        true
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some((path, f)) = self.now.take() {
            drop(f);
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Raftaki her şeyi yeniden bak: yeni ve değişen dosyaların etiketleri okunur, gerisi olduğu gibi kalır.
/// İptal edilirse None.
pub fn scan(shelf: &Shelf, live: &Scan) -> Option<Vec<Item>> {
    let mut found: Vec<Seen> = shelf.loose.iter().cloned().filter_map(seen).collect();
    let mut keep: Vec<Item> = Vec::new();
    for r in &shelf.roots {
        if r.is_dir() {
            walk(r, 0, &mut found, &live.cancel);
        } else {
            // çıkarılmış disk: geri takılınca yeniden taranır, o zamana dek liste dursun
            keep.extend(shelf.items.iter().filter(|i| i.path.starts_with(r)).cloned());
        }
    }
    live.total.store(found.len(), Relaxed);
    let old: HashMap<&Path, &Item> = shelf.items.iter().map(|i| (i.path.as_path(), i)).collect();
    // taşınan dosya: eski yerinde yok, adı ve boyu aynı → kimliği (listeleri, beğenileri) korunur
    let here: HashSet<&Path> = found.iter().map(|s| s.path.as_path()).collect();
    let mut moved: HashMap<(String, u64), u64> = shelf
        .items
        .iter()
        .filter(|i| !here.contains(i.path.as_path()) && !i.path.exists())
        .filter_map(|i| Some(((name_of(&i.path)?, i.size), i.track.id)))
        .collect();
    let mut folders: HashMap<PathBuf, Option<String>> = HashMap::new();
    let mut watch = Watch::start();
    let mut out: Vec<Item> = Vec::with_capacity(found.len());
    for s in &found {
        if live.cancel.load(Relaxed) {
            return None;
        }
        let known = old.get(s.path.as_path());
        let item = match known {
            Some(i) if i.size == s.size && i.modified == s.modified => (*i).clone(),
            _ => {
                let id = known.map(|i| i.track.id);
                let id = id.or_else(|| moved.remove(&(name_of(&s.path)?, s.size)));
                let new = watch.enter(s).then(|| read(&s.path, id, &mut folders)).flatten();
                match new {
                    Some(mut i) => {
                        (i.size, i.modified) = (s.size, s.modified);
                        i
                    }
                    None => {
                        live.done.fetch_add(1, Relaxed);
                        live.bad.fetch_add(1, Relaxed);
                        continue; // ses değil ya da bozuk
                    }
                }
            }
        };
        out.push(item);
        live.done.fetch_add(1, Relaxed);
    }
    out.extend(keep);
    let mut ids = HashSet::new();
    out.retain(|i| ids.insert(i.track.id));
    out.sort_by_cached_key(|i| {
        (
            i.by.to_lowercase(),
            i.album.to_lowercase(),
            i.disc,
            i.no,
            i.track.title().to_lowercase(),
        )
    });
    Some(out)
}

/// Rafa koymadan aç: "birlikte aç" ya da komut satırından gelen dosya ve klasörler
pub fn open(paths: &[PathBuf]) -> Vec<Track> {
    let mut s = Shelf::default();
    s.add(paths);
    let items = scan(&s, &Scan::default()).unwrap_or_default();
    items.into_iter().map(|i| i.track).collect()
}

fn name_of(p: &Path) -> Option<String> {
    Some(p.file_name()?.to_string_lossy().into_owned())
}

/// Dosyanın etiketlerini oku; `id` verilmezse yolundan türetilir
fn read(path: &Path, id: Option<u64>, folders: &mut HashMap<PathBuf, Option<String>>) -> Option<Item> {
    let mut tags = audio::read_tags(path).ok()?;
    let art = tags.cover.take().and_then(|b| save_cover(&b)).or_else(|| {
        let dir = path.parent()?.to_path_buf();
        folders
            .entry(dir)
            .or_insert_with_key(|d| save_cover(&std::fs::read(folder_image(d)?).ok()?))
            .clone()
    });
    Some(build(path, id.unwrap_or_else(|| id_of(path)), tags, art))
}

/// Klasördeki "cover.jpg", "folder.png"…
fn folder_image(dir: &Path) -> Option<PathBuf> {
    let list: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    let low = |s: Option<&std::ffi::OsStr>| s.map(|s| s.to_string_lossy().to_lowercase());
    COVER_NAMES.iter().find_map(|n| {
        list.iter()
            .find(|p| {
                low(p.file_stem()).as_deref() == Some(*n)
                    && low(p.extension()).is_some_and(|e| COVER_EXTS.contains(&e.as_str()))
            })
            .cloned()
    })
}

/// Kapak olabilecek bir resim dosyası mı
pub fn is_picture(p: &Path) -> bool {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase());
    ext.is_some_and(|e| COVER_EXTS.contains(&e.as_str()))
}

/// Kapağı kendi klasörümüze koy (aynı resim bir kez) → adresi
pub fn save_cover(bytes: &[u8]) -> Option<String> {
    let known = bytes.starts_with(&[0xff, 0xd8]) || bytes.starts_with(b"\x89PNG");
    if !known {
        return None;
    }
    let dir = crate::cache::dir()?.with_file_name("covers");
    let file = dir.join(format!("{:016x}.jpg", fnv(bytes.iter().copied())));
    if !file.exists() {
        std::fs::create_dir_all(&dir).ok()?;
        if bytes.len() < 250_000 {
            std::fs::write(&file, bytes).ok()?;
        } else {
            let img = image::load_from_memory(bytes).ok()?;
            let small = img.thumbnail(COVER_PX, COVER_PX).to_rgb8();
            small.save_with_format(&file, image::ImageFormat::Jpeg).ok()?;
        }
    }
    Some(format!("{ART}{}", file.to_string_lossy()))
}

/// "01 - Sanatçı - Parça.mp3" → (sanatçı, parça)
fn from_name(path: &Path) -> (String, String) {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().replace('_', " "))
        .unwrap_or_default();
    let digits = stem.chars().take_while(char::is_ascii_digit).count();
    let rest = stem[digits..].trim_start_matches(['.', ')', ' ', '-']);
    // "99 Luftballons": numara değil, adın kendisi; iz numarasını ayıran bir işaret ya da sıfır aranır
    let numbered = (1..=3).contains(&digits)
        && !rest.is_empty()
        && (stem.starts_with('0') || stem[digits..].trim_start().starts_with(['.', '-', ')']));
    let name = if numbered { rest } else { stem.as_str() };
    match name.split_once(" - ") {
        Some((a, t)) if !a.trim().is_empty() && !t.trim().is_empty() => {
            (a.trim().to_owned(), t.trim().to_owned())
        }
        _ => (String::new(), name.trim().to_owned()),
    }
}

fn build(path: &Path, id: u64, t: Tags, art: Option<String>) -> Item {
    let (by_name, title_name) = from_name(path);
    let or = |a: String, b: String| {
        if a.trim().is_empty() {
            b
        } else {
            a.trim().to_owned()
        }
    };
    let title = or(t.title, title_name);
    let artist = or(t.artist, or(t.album_artist.clone(), by_name));
    let shown = if artist.is_empty() {
        t!("Bilinmeyen sanatçı", "Unknown artist").to_owned()
    } else {
        artist.clone()
    };
    let url = path.to_string_lossy().into_owned();
    let track = Track {
        id,
        title: Some(title),
        user: Some(User {
            username: shown,
            ..User::default()
        }),
        artwork_url: art,
        waveform_url: Some(format!("{WAVE}{url}")),
        duration: Some(t.ms),
        full_duration: Some(t.ms),
        genre: Some(t.genre).filter(|g| !g.trim().is_empty()),
        media: Some(Media {
            transcodings: vec![Transcoding {
                url,
                preset: Some(t.badge),
                snipped: None,
                duration: Some(t.ms),
                format: Some(Format {
                    protocol: Some(PROTOCOL.to_owned()),
                    mime_type: None,
                }),
            }],
        }),
        // Last.fm ve sözler doğru adı buradan alır
        publisher_metadata: (!artist.is_empty()).then(|| Publisher {
            artist: Some(artist.clone()),
            explicit: None,
            album: None,
        }),
        ..Track::default()
    };
    Item {
        path: path.to_owned(),
        size: 0,
        modified: 0,
        album: t.album.trim().to_owned(),
        by: or(t.album_artist, artist),
        disc: t.disc,
        no: t.no,
        track,
    }
}

// ---------------------------------------------------------------- çalma ve bilgi

/// Bilinen dosyalar: yalnızca numarası elde olanın (benzer parçalar, yıl özeti) kendisini bulmak için
fn book() -> std::sync::MutexGuard<'static, BTreeMap<u64, Track>> {
    static BOOK: Mutex<BTreeMap<u64, Track>> = Mutex::new(BTreeMap::new());
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Raftan kalkmış ama bir listede duran dosya da bilinsin
pub fn know(t: &Track) {
    if is_file(t.id) {
        book().entry(t.id).or_insert_with(|| t.clone());
    }
}

pub fn known(id: u64) -> Option<Track> {
    book().get(&id).cloned()
}

fn path_in(t: &Track) -> Option<PathBuf> {
    Some(PathBuf::from(&t.pick_transcoding()?.url))
}

/// Dosyanın yeri: taşındıysa raftaki yeni yeri, yoksa listeye eklendiği andaki
pub fn path_of(t: &Track) -> Option<PathBuf> {
    if !is_file(t.id) {
        return None;
    }
    let now = known(t.id).as_ref().and_then(path_in).filter(|p| p.exists());
    now.or_else(|| path_in(t))
}

/// Dosyayı belleğe al
pub fn read_audio(path: &Path) -> Res<Vec<u8>> {
    let name = name_of(path).unwrap_or_default();
    let size = std::fs::metadata(path)
        .map_err(|_| {
            tf!(
                "dosya yerinde yok: {}",
                "the file is no longer there: {}",
                path.to_string_lossy()
            )
        })?
        .len();
    if size > SIZE_MAX {
        return Err(tf!("dosya çok büyük: {}", "the file is too large: {}", name));
    }
    std::fs::read(path).map_err(|e| tf!("{} okunamadı: {}", "couldn't read {}: {}", name, e))
}

/// Dalga formu; bir kez hesaplanır, sonra diskten gelir
pub fn wave(path: &Path, buckets: usize) -> Res<Vec<f32>> {
    const FINE: usize = 1200;
    let stamp = seen(path.to_owned()).map_or(0, |s| s.modified ^ s.size.rotate_left(20));
    let file = crate::cache::dir().map(|d| {
        d.with_file_name("waves")
            .join(format!("{:016x}.bin", id_of(path) ^ stamp))
    });
    let old = file.as_ref().and_then(|f| std::fs::read(f).ok());
    let fine: Vec<u8> = match old.filter(|b| !b.is_empty()) {
        Some(b) => b,
        None => {
            let peaks = audio::peaks(&read_audio(path)?.into(), FINE).ok_or("ses çözülemedi")?;
            let top = peaks.iter().copied().fold(0.05, f32::max);
            let b: Vec<u8> = peaks
                .iter()
                .map(|v| (v / top * 255.0).clamp(0.0, 255.0) as u8)
                .collect();
            if let Some(f) = file {
                let _ = f.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(f, &b);
            }
            b
        }
    };
    let v: Vec<f32> = fine.iter().map(|b| *b as f32 / 255.0).collect();
    Ok(crate::util::downsample_max(&v, buckets))
}

/// Yanındaki "parça.lrc" ya da dosyaya gömülü sözler
pub fn lyrics(t: &Track) -> Option<String> {
    let path = path_of(t)?;
    let beside = ["lrc", "LRC", "txt"].iter().find_map(|e| {
        let b = std::fs::read(path.with_extension(e)).ok()?;
        (b.len() < 400_000).then(|| String::from_utf8_lossy(&b).into_owned())
    });
    beside
        .or_else(|| audio::read_tags(&path).ok().map(|t| t.lyrics))
        .filter(|l| !l.trim().is_empty())
}

/// Dosyanın SoundCloud'daki karşılığı: benzer parçalar ve radyo onun üzerinden bulunur
pub fn twin(sc: &Sc, id: u64) -> Res<Track> {
    let t = known(id).ok_or("dosya bilinmiyor")?;
    let (artist, title) = t.scrobble_names();
    let item = crate::import::Item {
        artist,
        title,
        ms: t.duration_ms(),
    };
    let list = sc.search(&item.query(), 0)?;
    let first = list.first().cloned();
    crate::import::best(&item, list)
        .map(|x| x.1)
        .or(first)
        .ok_or_else(|| t!("SoundCloud'da benzeri yok", "nothing like it on SoundCloud").to_owned())
}

/// Dosyayı bulunduğu klasörde seçili göster
pub fn reveal(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // explorer kendi tırnak kuralını kullanır: yol tek parça verilmeli
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.to_string_lossy()))
            .spawn();
    }
    #[cfg(not(windows))]
    if let Some(d) = path.parent() {
        let _ = std::process::Command::new("xdg-open").arg(d).spawn();
    }
}

// ---------------------------------------------------------------- seçme penceresi

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Folders,
    Audio,
    /// bu listeye kapak
    Cover(u64),
    Font,
}

impl Pick {
    /// (pencerede görünen ad, uzantılar)
    fn kind(self) -> (&'static str, Vec<&'static str>) {
        match self {
            Pick::Folders => ("", Vec::new()),
            Pick::Audio => (t!("Ses dosyaları", "Audio files"), EXTS.to_vec()),
            Pick::Cover(_) => (t!("Resimler", "Pictures"), COVER_EXTS.to_vec()),
            Pick::Font => (t!("Yazı tipleri", "Fonts"), vec!["ttf", "otf"]),
        }
    }

    fn many(self) -> bool {
        matches!(self, Pick::Folders | Pick::Audio)
    }
}

/// Sistemin dosya ya da klasör seçme penceresi (çağıran iş parçacığını bekletir). Pencere yoksa Err
#[cfg(windows)]
pub fn choose(what: Pick, owner: isize) -> Result<Vec<PathBuf>, String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
        SIGDN_FILESYSPATH,
    };

    unsafe fn run(what: Pick, owner: isize) -> windows::core::Result<Vec<PathBuf>> {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut o = d.GetOptions()? | FOS_FORCEFILESYSTEM;
        if what.many() {
            o = o | FOS_ALLOWMULTISELECT;
        }
        if what == Pick::Folders {
            o = o | FOS_PICKFOLDERS;
        } else {
            let (name, exts) = what.kind();
            let name = HSTRING::from(name);
            let spec: Vec<String> = exts.iter().map(|e| format!("*.{e}")).collect();
            let spec = spec.join(";");
            let spec = HSTRING::from(spec.as_str());
            d.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(name.as_ptr()),
                pszSpec: PCWSTR(spec.as_ptr()),
            }])?;
        }
        d.SetOptions(o)?;
        // vazgeçmek de hata olarak döner
        if d.Show(HWND(owner)).is_err() {
            return Ok(Vec::new());
        }
        let list = d.GetResults()?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            let s = list.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            if let Ok(p) = s.to_string() {
                out.push(PathBuf::from(p));
            }
            CoTaskMemFree(Some(s.0 as *const _));
        }
        Ok(out)
    }

    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = run(what, owner).map_err(|e| e.message().to_string());
        if com.is_ok() {
            CoUninitialize();
        }
        r
    }
}

#[cfg(not(windows))]
pub fn choose(what: Pick, _owner: isize) -> Result<Vec<PathBuf>, String> {
    let own = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
    let mut zenity = own(&["--file-selection", "--separator=\n"]);
    let mut kde = own(&["--getopenfilename"]);
    if what.many() {
        zenity.push("--multiple".into());
    }
    if what == Pick::Folders {
        zenity.push("--directory".into());
        kde = own(&["--getexistingdirectory"]);
    } else {
        let (name, exts) = what.kind();
        let all: Vec<String> = exts.iter().map(|e| format!("*.{e}")).collect();
        zenity.push(format!("--file-filter={name} | {}", all.join(" ")));
        kde.extend([".".to_owned(), format!("{} | {name}", all.join(" "))]);
        if what.many() {
            kde.extend(own(&["--multiple", "--separate-output"]));
        }
    }
    for (cmd, args) in [("zenity", zenity), ("kdialog", kde)] {
        // komut yoksa sıradakine bak; vazgeçilirse çıktı boştur
        if let Ok(o) = std::process::Command::new(cmd).args(args).output() {
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            return Ok(text
                .lines()
                .filter(|l| !l.is_empty())
                .map(PathBuf::from)
                .collect());
        }
    }
    Err(t!(
        "zenity ya da kdialog kurulu değil",
        "zenity or kdialog isn't installed"
    )
    .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_from_file_names() {
        let n = |s: &str| {
            let (a, t) = from_name(Path::new(s));
            format!("{a}|{t}")
        };
        assert_eq!(n("/m/01 - Defne Kara - Gece Treni.mp3"), "Defne Kara|Gece Treni");
        assert_eq!(n("/m/07. Yağmur.flac"), "|Yağmur");
        assert_eq!(n("/m/03 Sabah.flac"), "|Sabah");
        assert_eq!(n("/m/Mavi Oda - Deniz.ogg"), "Mavi Oda|Deniz");
        assert_eq!(n("/m/99 Luftballons.mp3"), "|99 Luftballons");
        assert_eq!(n("/m/1979.mp3"), "|1979");
        assert_eq!(n("/m/gece_yarisi.mp3"), "|gece yarisi");
    }

    #[test]
    fn a_file_becomes_a_playable_track() {
        let tags = Tags {
            title: "Gece".into(),
            artist: "Defne".into(),
            album: "Şehir".into(),
            no: 3,
            ms: 185_000,
            badge: "FLAC 44,1 kHz".into(),
            ..Tags::default()
        };
        let p = Path::new("/müzik/3.flac");
        let i = build(p, id_of(p), tags, None);
        let t = &i.track;
        assert!(is_file(t.id) && !is_file(1_998_877_665));
        assert!(t.is_playable() && !t.is_preview() && !t.is_drm_only());
        assert_eq!(
            (t.title(), t.artist(), t.duration_ms()),
            ("Gece", "Defne", 185_000)
        );
        assert_eq!(t.scrobble_names(), ("Defne".into(), "Gece".into()));
        assert_eq!(path_of(t), Some(p.to_owned()));
        assert_eq!(t.waveform_json_url().as_deref(), Some("wave:///müzik/3.flac"));
        assert_eq!((i.album.as_str(), i.by.as_str(), i.no), ("Şehir", "Defne", 3));
        // listelerde saklanıp geri okununca aynı
        let back: Track = serde_json::from_str(&serde_json::to_string(t).unwrap()).unwrap();
        assert_eq!((back.id, path_of(&back)), (t.id, Some(p.to_owned())));
    }

    #[test]
    fn untagged_file_uses_its_name() {
        crate::i18n::apply(crate::i18n::LangPref::Turkish);
        let p = Path::new("/m/Kasvet - Voltage.mp3");
        let t = build(p, 1, Tags::default(), None).track;
        assert_eq!((t.title(), t.artist()), ("Voltage", "Kasvet"));
        let p = Path::new("/m/kayit.wav");
        let t = build(p, 1, Tags::default(), None).track;
        assert_eq!((t.title(), t.artist()), ("kayit", "Bilinmeyen sanatçı"));
        assert!(t.publisher_metadata.is_none());
    }

    #[test]
    fn shelf_keeps_folders_tidy() {
        let base = std::env::temp_dir().join(format!("rustcloud-raf-{}", std::process::id()));
        let sub = base.join("a/b");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("x.mp3"), b"?").unwrap();
        std::fs::write(base.join("not.txt"), b"?").unwrap();
        let mut s = Shelf::default();
        assert!(s.add(&[sub.join("x.mp3")]) && !s.add(&[sub.join("x.mp3")]));
        assert!(!s.add(&[base.join("not.txt")]));
        assert!(s.add(&[sub.clone()]));
        assert_eq!((s.roots.len(), s.loose.len()), (1, 0), "klasör dosyayı kapsar");
        assert!(s.add(&[base.clone()]) && !s.add(&[sub.clone()]));
        assert_eq!(s.roots, [base.clone()], "üst klasör alttakini kapsar");
        // içinde ses olmayan dosya elenir, tarama çökmez
        let live = Scan::default();
        assert!(scan(&s, &live).unwrap().is_empty());
        assert_eq!((live.total.load(Relaxed), live.done.load(Relaxed)), (1, 1));
        live.cancel.store(true, Relaxed);
        assert!(scan(&s, &live).is_none() || scan(&s, &live).unwrap().is_empty());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn albums_group_by_name_and_artist() {
        let mut s = Shelf::default();
        for (n, (album, by)) in [("A", "X"), ("A", "X"), ("A", "Y"), ("", "X"), ("a", "x")]
            .into_iter()
            .enumerate()
        {
            let t = Tags {
                title: format!("p{n}"),
                artist: by.into(),
                album: album.into(),
                ..Tags::default()
            };
            let p = PathBuf::from(format!("/m/{n}.mp3"));
            s.items.push(build(&p, id_of(&p), t, None));
        }
        let a = s.albums();
        assert_eq!(a.len(), 1, "tek parçalık albüm raf kaplamaz");
        assert_eq!((a[0].name.as_str(), a[0].tracks.len()), ("A", 3));
    }
}
