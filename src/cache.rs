//! Rust, cache.rs, son çalınan parçaların ses verisi için disk önbelleği — tekrar çalınca indirmeden başlar.
//! Windows: %LOCALAPPDATA%\rustcloud\cache, diğer: $XDG_CACHE_HOME/rustcloud ya da ~/.cache/rustcloud
//! "Çevrimdışı" işaretlenen parçalar yandaki offline klasöründe durur ve budanmaz; yalnızca uygulama içinde çalar.

use crate::player::Clip;
use crate::sc::{Res, Sc, Track};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::SystemTime;

/// Önbelleğin toplam boyut sınırı (parça sayısı sınırından önce dolarsa eskiler silinir)
const MAX_BYTES: u64 = 3 * 1024 * 1024 * 1024;

fn base() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")));
    base.map(|b| b.join("rustcloud"))
}

pub fn dir() -> Option<PathBuf> {
    base().map(|b| b.join("cache"))
}

// ---------- çevrimdışı parçalar

fn offline_file(id: u64) -> Option<PathBuf> {
    base().map(|b| b.join("offline").join(format!("{id}.audio")))
}

/// Çevrimdışı saklanan parçaların kimlikleri (diskteki dosyalara göre)
pub fn offline_ids() -> HashSet<u64> {
    base()
        .and_then(|b| std::fs::read_dir(b.join("offline")).ok())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str()?.strip_suffix(".audio")?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Çevrimdışı parçaların toplam boyutu, bayt
pub fn offline_bytes() -> u64 {
    base()
        .and_then(|b| std::fs::read_dir(b.join("offline")).ok())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

/// Parçayı kalıcı olarak sakla (önbellekte varsa yeniden indirmez)
pub fn pin(sc: &Sc, t: &Track, progress: &AtomicU32, cancel: &AtomicBool) -> Res<()> {
    let path = offline_file(t.id).ok_or("klasör bulunamadı")?;
    if path.exists() {
        return Ok(());
    }
    if t.is_preview() {
        return Err(t!(
            "bu parçanın yalnızca önizlemesi var",
            "only a preview of this track is available"
        )
        .into());
    }
    let bytes = match get(t.id) {
        Some(b) => b,
        None => sc.fetch_audio(t, progress, cancel)?,
    };
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &bytes)
        .and_then(|_| std::fs::rename(&tmp, &path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            tf!("diske yazılamadı: {}", "couldn't write to disk: {}", e)
        })
}

pub fn unpin(id: u64) {
    if let Some(p) = offline_file(id) {
        let _ = std::fs::remove_file(p);
    }
}

fn file(id: u64) -> Option<PathBuf> {
    dir().map(|d| d.join(format!("{id}.audio")))
}

/// Önbellekte varsa okur ve "son kullanılma" zamanını tazeler
pub fn get(id: u64) -> Option<Vec<u8>> {
    let path = file(id)?;
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() < 1024 {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    if let Ok(f) = std::fs::File::options().write(true).open(&path) {
        let _ = f.set_modified(SystemTime::now());
    }
    Some(bytes)
}

/// Yazar, sonra en yeni `keep` dosyayı (ve boyut sınırını) tutacak şekilde budar
pub fn put(id: u64, bytes: &[u8], keep: usize) {
    let (Some(d), Some(path)) = (dir(), file(id)) else {
        return;
    };
    if std::fs::create_dir_all(&d).is_err() {
        return;
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    prune(keep);
}

fn entries() -> Vec<(PathBuf, SystemTime, u64)> {
    let Some(d) = dir() else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(d) else {
        return Vec::new();
    };
    let mut v: Vec<(PathBuf, SystemTime, u64)> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "audio"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((e.path(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
        })
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1)); // en yeni önce
    v
}

pub fn prune(keep: usize) {
    let mut total = 0u64;
    for (i, (path, _, len)) in entries().into_iter().enumerate() {
        total += len;
        if i >= keep || total > MAX_BYTES {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// (dosya sayısı, toplam bayt)
pub fn usage() -> (usize, u64) {
    let e = entries();
    (e.len(), e.iter().map(|x| x.2).sum())
}

pub fn clear() {
    for (path, _, _) in entries() {
        let _ = std::fs::remove_file(path);
    }
}

/// Çalınmaya hazır ses: indirir/önbellekten okur; `normalize` açıksa seviyesini de ölçer
/// (ölçüm önbelleğe yazılır, ses thread'i oradan okur)
pub fn fetch_clip(
    sc: &Sc,
    t: &Track,
    progress: &AtomicU32,
    cancel: &AtomicBool,
    keep: usize,
    normalize: bool,
) -> Res<Clip> {
    let data = fetch(sc, t, progress, cancel, keep)?;
    // YouTube kartlarında süre yazmaz, satırlarda yuvarlaktır: dosyanınki doğrusu
    let own = if t.is_yt() {
        crate::yt::length_of(&data)
    } else {
        None
    };
    let clip = Clip::new(t.id, data, own.unwrap_or_else(|| t.duration_ms()));
    if normalize && !cancel.load(Relaxed) {
        crate::audio::track_gain(clip.id, &clip.data, clip.dur.unwrap_or_default());
    }
    Ok(clip)
}

fn offline(id: u64) -> Option<Vec<u8>> {
    let b = std::fs::read(offline_file(id)?).ok()?;
    (b.len() > 1024).then_some(b)
}

/// Parçanın bu bilgisayardaki sesi: kendi dosyası, çevrimdışı kopyası ya da önbellekteki
pub fn kept(t: &Track) -> Option<Vec<u8>> {
    match crate::files::path_of(t) {
        Some(path) => crate::files::read_audio(&path).ok(),
        None => offline(t.id).or_else(|| get(t.id)),
    }
}

/// Önce çevrimdışı depo ve önbellek, yoksa SoundCloud; `keep` 0 ise önbellek kullanılmaz
fn fetch(sc: &Sc, t: &Track, progress: &AtomicU32, cancel: &AtomicBool, keep: usize) -> Res<Vec<u8>> {
    if let Some(path) = crate::files::path_of(t) {
        let b = crate::files::read_audio(&path)?;
        progress.store(1000, Relaxed);
        return Ok(b);
    }
    if let Some(b) = offline(t.id) {
        progress.store(1000, Relaxed);
        return Ok(b);
    }
    if keep > 0 {
        if let Some(b) = get(t.id) {
            progress.store(1000, Relaxed);
            return Ok(b);
        }
    }
    let bytes = sc.fetch_audio(t, progress, cancel)?;
    // önizlemeler (30 sn) önbelleğe alınmaz: giriş yapınca tam hali gelebilir
    if keep > 0 && !t.is_preview() {
        put(t.id, &bytes, keep);
    }
    Ok(bytes)
}
