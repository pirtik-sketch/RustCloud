//! Rust, probe.rs, `rustcloud --probe <arama>` — arama → indirme → rodio çözme → sarma testini stdout'a yazar

use crate::audio::{Fx, SymSource};
use crate::player::panic_text;
use crate::sc::Sc;
use rodio::Source;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::time::Duration;

/// Çıkış kodu: 0 = en az bir parça baştan sona sorunsuz, 1 = hiçbiri, 2 = arama başarısız.
pub fn run(query: &str) -> i32 {
    let sc = Sc::new();
    let tracks = match sc.search(query, 0) {
        Ok(t) => t,
        Err(e) => {
            println!("ARAMA HATASI: {e}");
            return 2;
        }
    };
    let playable: Vec<_> = tracks.iter().filter(|t| t.is_playable()).collect();
    let drm = tracks.iter().filter(|t| t.is_drm_only()).count();
    println!(
        "arama '{query}': {} parça, {} çalınabilir, {drm} DRM",
        tracks.len(),
        playable.len()
    );

    // bilgi amaçlı: öneriler ve ilk sanatçının profil uç noktaları (çıkış kodunu etkilemez)
    match sc.suggest(query) {
        Ok(v) => println!(
            "öneriler: {} → {:?}",
            v.len(),
            v.iter().take(4).collect::<Vec<_>>()
        ),
        Err(e) => println!("ÖNERİ HATASI: {e}"),
    }
    if let Some(uid) = tracks.iter().find_map(|t| t.artist_id()) {
        match sc.profile(uid) {
            Ok(p) => println!(
                "profil #{uid} '{}': {} takipçi, {} parça, afiş {}, {} bağlantı, {} öne çıkan",
                p.username,
                p.followers,
                p.tracks,
                p.banner_url.is_some(),
                p.links.len(),
                p.spotlight.len()
            ),
            Err(e) => println!("PROFİL HATASI: {e}"),
        }
        use crate::sc::{LibPage, ProfileTab};
        for tab in [
            ProfileTab::Popular,
            ProfileTab::Tracks,
            ProfileTab::Albums,
            ProfileTab::Playlists,
            ProfileTab::Reposts,
        ] {
            match sc.profile_tab(uid, tab) {
                Ok(LibPage::Tracks(t, _)) => println!("  {tab:?}: {} parça", t.len()),
                Ok(LibPage::Entries(e, _)) => println!("  {tab:?}: {} öğe", e.len()),
                Err(e) => println!("  {tab:?} HATASI: {e}"),
            }
        }
    }

    if let Some(t) = tracks.iter().max_by_key(|t| t.comment_count.unwrap_or(0)) {
        match sc.comments(t.id) {
            Ok((c, more)) => println!(
                "yorumlar #{}: {} yorum (sayaç {:?}), {} zamanlı, devamı {}",
                t.id,
                c.len(),
                t.comment_count,
                c.iter().filter(|c| c.timestamp.is_some()).count(),
                more.is_some()
            ),
            Err(e) => println!("YORUM HATASI: {e}"),
        }
    }

    let mut ok = 0;
    for t in playable.iter().take(3) {
        let tc = t.pick_transcoding().expect("is_playable kontrol edildi");
        println!(
            "\n#{} '{}' — {} / {:?} / {} ms",
            t.id,
            t.title(),
            tc.protocol(),
            tc.preset,
            t.duration_ms()
        );
        let (progress, cancel) = (AtomicU32::new(0), AtomicBool::new(false));
        let bytes = match sc.fetch_audio(t, &progress, &cancel) {
            Ok(b) => b,
            Err(e) => {
                println!("  İNDİRME HATASI: {e}");
                continue;
            }
        };
        let head: Vec<String> = bytes.iter().take(12).map(|b| format!("{b:02x}")).collect();
        println!(
            "  indirildi: {} bayt, ilk baytlar {}",
            bytes.len(),
            head.join(" ")
        );

        match panic::catch_unwind(AssertUnwindSafe(|| decode_check(bytes, t.duration_ms()))) {
            Ok(Ok(report)) => {
                println!("  ÇÖZME OK: {report}");
                ok += 1;
            }
            Ok(Err(e)) => println!("  ÇÖZME HATASI: {e}"),
            Err(p) => println!("  ÇÖZÜCÜ PANIC: {}", panic_text(&p)),
        }
    }
    if ok > 0 {
        0
    } else {
        1
    }
}

fn decode_check(bytes: Vec<u8>, dur_ms: u64) -> Result<String, String> {
    // efekt zinciri: tempo 1.25, +2 yarım ton, vokal kısma, yankı, 8D → çıktı ≈ süre / 1.25
    let fx = Fx::new();
    fx.set_tempo(1.25);
    fx.set_pitch(2.0);
    fx.set_vocal(0.5);
    fx.set_reverb(0.5, 0.8);
    fx.set_pan8d(0.2);
    let t0 = std::time::Instant::now();
    let fxd = SymSource::new_blocking(bytes.clone(), fx).map_err(|e| format!("efektli: {e}"))?;
    let per = fxd.sample_rate() as f64 * fxd.channels() as f64;
    let (mut n, mut bad) = (0usize, 0usize);
    // CI'yi uzatmamak için en fazla 5 dakikalık ses denenir
    let cap = (per * 300.0) as usize;
    for x in fxd.take(cap) {
        n += 1;
        if !x.is_finite() || x.abs() > 4.0 {
            bad += 1;
        }
    }
    let fx_line = format!(
        "efektli (1.25x, +2 ton, vokal, yankı, 8D): {:.1} sn çıktı, beklenen ≈ {:.1} sn, bozuk örnek {bad}, {:.1} sn'de işlendi",
        n as f64 / per.max(1.0),
        (dur_ms as f64 / 1000.0 / 1.25).min(300.0),
        t0.elapsed().as_secs_f64()
    );
    let mut dec = SymSource::new_blocking(bytes, Fx::new()).map_err(|e| format!("SymSource::new: {e}"))?;
    let (ch, rate) = (dec.channels(), dec.sample_rate());
    let dec_total = dec.total();
    let per_sec = rate as usize * ch as usize;

    // ilk 10 saniye
    let first = dec.by_ref().take(per_sec * 10).count();
    // ortaya sar, 2 saniye daha oku
    let target = Duration::from_millis(dur_ms / 2);
    let seek = dec.try_seek(target).map_err(|e| format!("{e:?}"));
    let after_seek = dec.by_ref().take(per_sec * 2).count();
    // kalanı sona kadar
    let rest = dec.count();
    let total_sec = (first + after_seek + rest) as f64 / per_sec.max(1) as f64;
    Ok(format!(
        "{ch} kanal, {rate} Hz, ilk10sn={first} örnek, sarma({:.0}sn)={seek:?}, sarma sonrası={after_seek}, \
         okunan toplam ≈ {total_sec:.1} sn, çözücünün süresi {dec_total:?}\n  {fx_line}",
        target.as_secs_f64()
    ))
}

/// `RustCloud --probe-write`: girişsiz yazma isteklerine sunucunun nasıl yanıt verdiğini gösterir.
/// 401 → kimlik doğrulama bekleniyor (yol açık); 403 + DataDome → bot koruması kapıda kesiyor.
pub fn run_write() -> i32 {
    let sc = Sc::new();
    for (method, path) in [
        ("GET", "/me"),
        ("PUT", "/users/1/track_likes/1"),
        ("POST", "/playlists"),
        ("POST", "/me/followings/1"),
    ] {
        println!("{method} {path} → {}", sc.diag_request(method, path));
    }
    0
}
