//! Rust, probe.rs, `rustcloud --probe <arama>` — arama → indirme → rodio çözme → sarma testini stdout'a yazar;
//! indirilen parçaların ritmini ve otomatik DJ'nin aralarına kuracağı geçişi de gösterir

use crate::audio::{Fx, SymSource};
use crate::dj;
use crate::player::{panic_text, Clip};
use crate::sc::{Sc, Track};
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
    let mut clips: Vec<Clip> = Vec::new();
    for t in playable.iter().take(3) {
        let (clip, good) = check(&sc, t);
        clips.extend(clip);
        ok += usize::from(good);
    }
    if let Err(p) = panic::catch_unwind(AssertUnwindSafe(|| dj_check(&clips))) {
        println!("DJ PANIC: {}", panic_text(&p));
    }
    if ok > 0 {
        0
    } else {
        1
    }
}

/// Parçayı indir, çöz, sar → (inen ses, sorunsuz mu)
fn check(sc: &Sc, t: &Track) -> (Option<Clip>, bool) {
    let Some(tc) = t.pick_transcoding() else {
        return (None, false);
    };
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
            return (None, false);
        }
    };
    let head: Vec<String> = bytes.iter().take(12).map(|b| format!("{b:02x}")).collect();
    println!(
        "  indirildi: {} bayt, ilk baytlar {}",
        bytes.len(),
        head.join(" ")
    );
    let clip = Clip::new(t.id, bytes.clone(), t.duration_ms());
    let good = match panic::catch_unwind(AssertUnwindSafe(|| decode_check(bytes, t.duration_ms()))) {
        Ok(Ok(report)) => {
            println!("  ÇÖZME OK: {report}");
            true
        }
        Ok(Err(e)) => {
            println!("  ÇÖZME HATASI: {e}");
            false
        }
        Err(p) => {
            println!("  ÇÖZÜCÜ PANIC: {}", panic_text(&p));
            false
        }
    };
    (Some(clip), good)
}

/// `RustCloud --probe-track <parça no ya da link>`: tek parçanın hangi yayınları var, uygulamada çalıyor mu.
/// Çıkış kodu: 0 = çaldı, 1 = çalınamıyor, 2 = parça bulunamadı
pub fn run_track(what: &str) -> i32 {
    let sc = Sc::new();
    let found = match what.parse::<u64>() {
        Ok(id) => sc.track_by_id(id),
        Err(_) => sc.resolve(what).and_then(|(_, list)| {
            let first = list.into_iter().next();
            first.ok_or_else(|| "bağlantıda parça yok".to_owned())
        }),
    };
    let t = match found {
        Ok(t) => t,
        Err(e) => {
            println!("PARÇA HATASI: {e}");
            return 2;
        }
    };
    println!(
        "#{} '{}' ({}), {:.0} sn\n  yayınlar: {}",
        t.id,
        t.title(),
        t.artist(),
        t.duration_ms() as f64 / 1000.0,
        t.transcoding_summary()
    );
    if !t.is_playable() {
        println!("  uygulamada çalınamaz: {}", t.note().unwrap_or_default());
        return 1;
    }
    i32::from(!check(&sc, &t).1)
}

/// İndirilen parçaların uçları ve aralarındaki geçiş planı (yalnızca hesap; yeni istek yapmaz)
fn dj_check(clips: &[Clip]) {
    println!("\notomatik DJ:");
    let mut before: Option<(dj::Edge, f64)> = None;
    for c in clips {
        let total = c.dur.map_or(0.0, |d| d.as_secs_f64());
        let t0 = std::time::Instant::now();
        let (head, tail) = (dj::edge_of(c, None), dj::edge_of(c, Some(total)));
        let took = t0.elapsed().as_secs_f64();
        let show = |e: &Option<dj::Edge>| match e.and_then(|e| e.grid) {
            Some(g) => format!("{:.2} bpm (güven {:.2})", g.bpm(), g.sure),
            None => "ritim yok".into(),
        };
        println!(
            "  #{}: baş {}, son {} · müzik {:.2}–{:.1} / {total:.1} sn · {took:.1} sn'de · konum farkı {}",
            c.id,
            show(&head),
            show(&tail),
            head.map_or(0.0, |e| e.from),
            tail.map_or(0.0, |e| e.to),
            position_check(c, total).map_or("ölçülemedi".into(), |d| format!("{d:.2} ms"))
        );
        if let (Some((out, total)), Some(inn)) = (&before, &head) {
            match dj::plan(out, inn, *total, 5.0) {
                Some(m) => println!(
                    "    geçiş: {:.2} sn'de, {:.1} sn sürer, yeni parça {:.2} sn'den ve {:.4} hızda, vuruşlu: {}",
                    m.out_at,
                    m.len,
                    m.in_at,
                    m.tempo,
                    m.beat.is_some()
                ),
                None => println!("    geçiş planı çıkmadı"),
            }
        }
        before = tail.map(|e| (e, total));
    }
}

/// Çözümlemenin saniyesi ile çaların saniyesi aynı ana mı denk geliyor: aynı yerin iki çözümü karşılaştırılır (ms)
fn position_check(c: &Clip, total: f64) -> Option<f64> {
    let at = (total * 0.6).floor();
    let (mono, rate, start) = crate::audio::decode_part(&c.data, at - 1.0, 3.0)?;
    let mut src = SymSource::new_blocking(c.data.to_vec(), Fx::new()).ok()?;
    src.try_seek(Duration::from_secs_f64(at)).ok()?;
    let ch = src.channels() as usize;
    let n = rate as usize / 4;
    let raw: Vec<f32> = src.take(n * ch).collect();
    let played: Vec<f32> = raw
        .chunks_exact(ch)
        .map(|f| f.iter().sum::<f32>() / ch as f32)
        .collect();
    // sarmadan sonraki ilk paket önceki paketin kalıntısını taşır: onu atla
    let skip = 2048;
    let base = ((at - start) * rate as f64).round() as i64;
    let span = rate as i64 / 20;
    let best = (-span..=span).max_by(|a, b| {
        let score = |d: i64| -> f64 {
            (skip..played.len())
                .step_by(3)
                .filter_map(|i| Some(*mono.get((base + d + i as i64) as usize)? as f64 * played[i] as f64))
                .sum()
        };
        score(*a).total_cmp(&score(*b))
    })?;
    Some(best as f64 * 1000.0 / rate as f64)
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
