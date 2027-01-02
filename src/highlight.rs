//! Rust, highlight.rs, parçanın en güzel yeri — SoundCloud'da en çok yorum alan an ve dalga formunun yükselişi birlikte
//! puanlanır; parçanın tamamı değil, yalnızca o bölümün sesi indirilir

use crate::player::Clip;
use crate::sc::{Res, Sc, Track};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

/// Dinletilen bölümün uzunluğu, sn
pub const LEN: f64 = 15.0;
const WAVE_BUCKETS: usize = 600;

#[derive(Clone)]
pub struct Highlight {
    pub clip: Clip,
    /// bölümün `clip` içinde başladığı saniye
    pub at: f64,
    /// parçanın kaçıncı saniyesi
    pub song_at: f64,
    /// seviye eşitleme kazancı
    pub gain: Option<f32>,
}

/// En vurucu bölümün başladığı saniye. `talk`: yorumların yazıldığı saniyeler, `wave`: parça boyunca 0..1 düzeyler
pub fn spot(dur: f64, talk: &[f64], wave: &[f32], len: f64) -> f64 {
    let (lo, hi) = ((dur * 0.04).min(8.0), dur - len - (dur * 0.03).min(6.0));
    if hi <= lo {
        return 0.0;
    }
    // çalmadan yazılan yorumlar 0:00'a, bitince yazılanlar en sona düşer
    let talk: Vec<f64> = talk
        .iter()
        .copied()
        .filter(|c| (2.0..dur - 2.0).contains(c))
        .collect();
    // yorum genellikle an geçtikten az sonra yazılır: bölüm, yorumların toplandığı yerden 4 sn önce başlasın
    let near = |x: f64| match x {
        x if !(0.0..=len).contains(&x) => 0.0,
        x if x < 4.0 => x / 4.0,
        x => 1.0 - 0.6 * (x - 4.0) / (len - 4.0),
    };
    let level = |a: f64, b: f64| -> f64 {
        let at = |t: f64| ((t / dur).clamp(0.0, 1.0) * wave.len() as f64) as usize;
        let part = &wave[at(a).min(wave.len())..at(b).min(wave.len())];
        part.iter().map(|v| *v as f64).sum::<f64>() / part.len().max(1) as f64
    };
    let steps = ((hi - lo) * 2.0) as usize + 1;
    let of: Vec<(f64, f64, f64)> = (0..steps)
        .map(|i| {
            let t = lo + i as f64 * 0.5;
            let said = talk.iter().map(|c| near(c - t)).sum::<f64>();
            let loud = level(t + 2.0, t + len);
            let rise = (level(t + 3.0, t + 9.0) - level(t - 6.0, t + 2.0)).max(0.0);
            (t, said, loud * 0.8 + rise)
        })
        .collect();
    let top = |f: fn(&(f64, f64, f64)) -> f64| of.iter().map(f).fold(1e-6, f64::max);
    let (most, best) = (top(|x| x.1), top(|x| x.2));
    // birkaç yorum rastlantı olabilir; çoğaldıkça sözü onlar söyler
    let trust = (talk.len() as f64 / 25.0).min(1.0) * 0.8;
    let score = |x: &(f64, f64, f64)| trust * x.1 / most + (1.0 - trust) * x.2 / best;
    of.iter()
        .max_by(|a, b| score(a).total_cmp(&score(b)))
        .map_or(0.0, |x| x.0)
}

/// Bölümü bul ve sesini getir. `at`: yeri belliyse o saniye; `normalize`: seviyesini de ölç
pub fn fetch(
    sc: &Sc,
    t: &Track,
    at: Option<f64>,
    len: f64,
    normalize: bool,
    cancel: &AtomicBool,
) -> Res<Highlight> {
    // YouTube kartında süre yazmaz
    let full = match t.is_yt() && t.duration_ms() == 0 {
        true => sc.track_by_id(t.id).ok(),
        false => None,
    };
    let t = full.as_ref().unwrap_or(t);
    let dur = t.duration_ms() as f64 / 1000.0;
    // yer aranırken akış adresi de alınır: ikisi art arda beklenmesin
    let (song_at, whole, stream) = std::thread::scope(|s| {
        let find = s.spawn(|| at.unwrap_or_else(|| find_spot(sc, t, dur, len)));
        let whole = crate::cache::kept(t);
        let stream = whole.is_none().then(|| sc.open_stream(t));
        (find.join().unwrap_or(0.0), whole, stream)
    });
    if cancel.load(Relaxed) {
        return Err("iptal".into());
    }
    let (data, start) = match (whole, stream) {
        (Some(b), _) => (b, 0.0),
        (None, Some(s)) => sc.piece(&s?, dur, song_at, len + 1.5, cancel)?,
        (None, None) => return Err("ses yok".into()),
    };
    let clip = Clip::new(t.id, data, t.duration_ms());
    let gain = normalize.then(|| {
        let known = crate::loudness::cached(t.id);
        // parçanın yalnızca bir bölümü: ölçüm parçanınki olarak saklanmaz
        let of = known.or_else(|| crate::audio::measure(&clip.data, Duration::from_secs(60)));
        of.map_or(1.0, |(l, p)| crate::loudness::gain_for(l, p))
    });
    Ok(Highlight {
        clip,
        at: (song_at - start).max(0.0),
        song_at,
        gain,
    })
}

fn find_spot(sc: &Sc, t: &Track, dur: f64, len: f64) -> f64 {
    let (talk, wave) = std::thread::scope(|s| {
        let talk = s.spawn(|| match t.comment_count {
            Some(0) => Vec::new(),
            _ => sc.comment_times(t.id).unwrap_or_default(),
        });
        let wave = t
            .waveform_json_url()
            .and_then(|u| sc.waveform(&u, WAVE_BUCKETS).ok());
        (talk.join().unwrap_or_default(), wave.unwrap_or_default())
    });
    if talk.is_empty() && wave.is_empty() {
        return (dur * 0.35).min((dur - len).max(0.0));
    }
    spot(dur, &talk, &wave, len)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 200 sn'lik parça: 60. ve 140. saniyelerde yükselen iki bölüm
    fn wave() -> Vec<f32> {
        (0..600)
            .map(|i| match i / 3 {
                60..=89 => 0.8,
                140..=179 => 0.95,
                _ => 0.35,
            })
            .collect()
    }

    #[test]
    fn follows_the_comments() {
        // 62-66 arasında toplanmış yorumlar; başa ve sona yığılanlar sayılmaz
        let mut talk: Vec<f64> = (0..40).map(|i| 62.0 + (i % 9) as f64 * 0.5).collect();
        talk.extend([0.0; 60]);
        talk.extend([199.5; 30]);
        talk.extend((0..20).map(|i| i as f64 * 10.0));
        let t = spot(200.0, &talk, &wave(), 15.0);
        assert!((55.0..=62.0).contains(&t), "{t}");
    }

    #[test]
    fn falls_back_to_the_loudest_rise() {
        let t = spot(200.0, &[], &wave(), 15.0);
        assert!((134.0..=141.0).contains(&t), "{t}");
        // iki yorum kararı değiştirmez
        let t = spot(200.0, &[20.0, 21.0], &wave(), 15.0);
        assert!((134.0..=141.0).contains(&t), "{t}");
    }

    #[test]
    fn short_and_odd_tracks() {
        assert_eq!(spot(14.0, &[3.0], &[0.5; 10], 15.0), 0.0);
        assert_eq!(spot(0.0, &[], &[], 15.0), 0.0);
        let t = spot(30.0, &[], &[0.5; 10], 15.0);
        assert!(t >= 0.0 && t <= 15.0);
        let t = spot(100.0, &[50.0, f64::NAN], &[], 15.0);
        assert!(t.is_finite());
    }
}
