//! Rust, updater.rs, uygulama içinden güncelleme: GitHub sürümündeki exe'yi indirir, çalışan dosyanın
//! yanına koyar ve yer değiştirir (Windows çalışan exe'nin adını değiştirmeye izin verir, silmeye değil),
//! sonra yeniden başlatır. Eski dosya bir sonraki açılışta silinir.

use crate::sc::{Res, Sc};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Bu platform için sürümdeki dosya adı
pub fn asset_name() -> &'static str {
    if cfg!(windows) {
        "RustCloud-windows-x64.exe"
    } else {
        "RustCloud-linux-x64"
    }
}

fn old_path(exe: &Path) -> PathBuf {
    exe.with_extension("old")
}

/// Açılışta: önceki güncellemeden kalan eski dosyayı sil
pub fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_path(&exe));
        let _ = std::fs::remove_file(exe.with_extension("new"));
    }
}

/// İndir, doğrula, çalışan dosyanın yerine koy. `progress` 0..1000.
pub fn download_and_install(sc: &Sc, url: &str, progress: &AtomicU32) -> Res<PathBuf> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let resp = sc.get_raw(url)?;
    let total: u64 = resp
        .header("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader().take(200 * 1024 * 1024);
    let mut bytes = Vec::with_capacity(total as usize);
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        if total > 0 {
            progress.store((bytes.len() as u64 * 1000 / total).min(999) as u32, Relaxed);
        }
    }
    if total > 0 && bytes.len() as u64 != total {
        return Err(t!("indirme yarım kaldı", "the download was incomplete").into());
    }
    // gerçekten çalıştırılabilir dosya mı
    let magic_ok = if cfg!(windows) {
        bytes.starts_with(b"MZ")
    } else {
        bytes.starts_with(b"\x7fELF")
    };
    if bytes.len() < 1024 * 1024 || !magic_ok {
        return Err(t!(
            "indirilen dosya geçerli bir uygulama değil",
            "the downloaded file is not a valid program"
        )
        .into());
    }
    let new = exe.with_extension("new");
    std::fs::write(&new, &bytes)
        .map_err(|e| tf!("yazılamadı ({}): {}", "couldn't write ({}): {}", new.display(), e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755));
    }
    let old = old_path(&exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        tf!(
            "eski sürüm kenara alınamadı: {}",
            "couldn't move the old version aside: {}",
            e
        )
    })?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        // geri al: eski sürüm yerinde kalsın
        let _ = std::fs::rename(&old, &exe);
        return Err(tf!(
            "yeni sürüm yerleştirilemedi: {}",
            "couldn't put the new version in place: {}",
            e
        ));
    }
    progress.store(1000, Relaxed);
    Ok(exe)
}

/// Yeni sürümü başlat ve bu süreci kapat
pub fn restart(exe: &Path) -> Result<(), String> {
    // bu süreç henüz kapanmadı: yenisi işi ona devredip kapanmasın
    std::process::Command::new(exe)
        .arg("--new")
        .spawn()
        .map_err(|e| e.to_string())?;
    std::process::exit(0);
}
