//! Rust, cache.rs, son çalınan parçaların ses verisi için disk önbelleği — tekrar çalınca indirmeden başlar.
//! Windows: %LOCALAPPDATA%\rustcloud\cache, diğer: $XDG_CACHE_HOME/rustcloud ya da ~/.cache/rustcloud

use crate::sc::{Res, Sc, Track};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::SystemTime;

/// Önbelleğin toplam boyut sınırı (parça sayısı sınırından önce dolarsa eskiler silinir)
const MAX_BYTES: u64 = 3 * 1024 * 1024 * 1024;

pub fn dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")));
    base.map(|b| b.join("rustcloud").join("cache"))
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

/// Önce önbellek, yoksa SoundCloud; `keep` 0 ise önbellek kullanılmaz
pub fn fetch(sc: &Sc, t: &Track, progress: &AtomicU32, cancel: &AtomicBool, keep: usize) -> Res<Vec<u8>> {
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
