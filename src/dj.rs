//! Rust, dj.rs, otomatik DJ — biten ve başlayan parçanın uçlarını çözümleyip geçişi planlar.
//! Tempolar yakınsa yeni parça eskisinin temposuna getirilir (ton değişmez), vuruşları ve ölçü başları üst üste
//! biner, bas ortada el değiştirir. Ritim bulunamazsa ya da tempolar uzaksa geçiş sadedir; yalnızca yeri iyi seçilir.

use crate::audio::{Deck, Glide};
use crate::beat::{onsets, Grid};
use crate::dsp::Lane;
use crate::player::Clip;
use std::sync::Mutex;

/// Uçlardan bu kadarı çözümlenir (sn)
const SPAN: f64 = 72.0;
/// Yeni parça en çok bu oranda hızlanıp yavaşlar
const STRETCH: f64 = 0.08;
/// Ritmine bu kadar güvenilmeyen parçada vuruş eşlenmez
const SURE: f32 = 0.6;
/// Kaynağı hazırlamaya yetecek süre (sn)
const READY: f64 = 0.4;
/// Yeni parçanın kendi temposuna dönme süresi (sn)
const GLIDE: f64 = 8.0;

/// Bir parçanın ucu; zamanlar parçanın başından saniye
#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub grid: Option<Grid>,
    /// müziğin duyulmaya başladığı yer
    pub from: f64,
    /// müziğin asıl bittiği yer: sonrası sönme, sessizlik ya da uzun bir kuyruk
    pub to: f64,
}

/// Planlanmış geçiş
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    /// eski parçada geçişin başı
    pub out_at: f64,
    /// yeni parçada başlanan yer
    pub in_at: f64,
    /// geçişin süresi (eski parçanın saniyesi)
    pub len: f64,
    /// yeni parçanın geçiş boyunca temposu (1 = kendi temposu)
    pub tempo: f64,
    /// vuruşlar eşlendiyse eski parçanın vuruş aralığı
    pub beat: Option<f64>,
    /// gösterilecek tempolar: eski, yeni
    pub bpm: (f32, f32),
}

/// Bir ucu çözümle; `offset`: ilk örneğin parçadaki yeri
pub fn edge(mono: &[f32], rate: u32, offset: f64) -> Edge {
    const BLOCK: f64 = 0.05;
    /// "Hâlâ çalıyor" için bakılan pencere: yarım saniyede en az bir vuruş olur
    const WINDOW: usize = 10;
    let n = ((rate as f64 * BLOCK) as usize).max(1);
    let end = offset + mono.len() as f64 / rate.max(1) as f64;
    let power: Vec<f32> = mono
        .chunks(n)
        .map(|c| c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32)
        .collect();
    // geriye doğru yarım saniyelik ortalama, dB
    let level: Vec<f32> = (0..power.len())
        .map(|i| {
            let part = &power[(i + 1).saturating_sub(WINDOW)..=i];
            10.0 * (part.iter().sum::<f32>() / part.len() as f32 + 1e-10).log10()
        })
        .collect();
    if level.is_empty() {
        return Edge {
            grid: None,
            from: offset,
            to: end,
        };
    }
    let mut sorted = level.clone();
    sorted.sort_by(f32::total_cmp);
    let loud = sorted[(sorted.len() - 1) * 9 / 10];
    let time = |i: usize| offset + i as f64 * BLOCK;
    let last = |min: f32| {
        level
            .iter()
            .rposition(|x| *x > loud - min)
            .map_or(end, |i| time(i + 1))
    };
    let start = 10f32.powf((loud - 40.0) / 10.0);
    let from = power.iter().position(|x| *x > start).map_or(offset, time);
    // sesin 16 dB düştüğü yer: sönmenin ortası, düz bitişin sonu
    let (to, heard) = (last(16.0), last(45.0));
    let o = onsets(mono, rate);
    let secs = mono.len() as f64 / rate.max(1) as f64;
    let grid = o.grid(0.0, secs).map(|g| Grid {
        first: g.first + offset,
        ..g
    });
    Edge {
        grid,
        from,
        // çok uzun, sessiz bir son varsa onu da müzik say: en çok 40 sn'si atlanır
        to: to.max(heard - 40.0).min(end),
    }
}

/// `t`den önceki (tam üstündeki dahil) ölçü başı
fn bar_before(g: &Grid, t: f64) -> f64 {
    let bar = g.period * 4.0;
    g.first + ((t - g.first) / bar + 1e-6).floor() * bar
}

fn bar_after(g: &Grid, t: f64) -> f64 {
    let bar = g.period * 4.0;
    g.first + ((t - g.first) / bar - 1e-6).ceil() * bar
}

/// Yeni parçanın eskisine uyması için gereken tempo; iki katı ya da yarısı da olur (85 ile 170 aynı vuruşta gider)
fn match_tempo(out: &Grid, inn: &Grid) -> f64 {
    [0.5, 1.0, 2.0]
        .map(|k| inn.period / (out.period * k))
        .into_iter()
        .min_by(|a, b| a.ln().abs().total_cmp(&b.ln().abs()))
        .unwrap_or(1.0)
}

/// İki uçtan geçiş planı. `total`: eski parçanın süresi, `plain`: vuruşsuz geçişin süresi
pub fn plan(out: &Edge, inn: &Edge, total: f64, plain: f64) -> Option<Mix> {
    let bpm = |e: &Edge| e.grid.filter(|g| g.sure >= SURE).map_or(0.0, |g| g.bpm() as f32);
    let shown = (bpm(out), bpm(inn));
    // parçanın ilk yarısında geçiş yapma
    let early = total * 0.5;
    if let (Some(a), Some(b)) = (out.grid, inn.grid) {
        let tempo = match_tempo(&a, &b);
        if a.sure >= SURE && b.sure >= SURE && (tempo - 1.0).abs() <= STRETCH {
            // 4 ölçü (~8 sn); uzun kulüp parçalarında girişler ve çıkışlar da uzun: 8 ölçü
            let long = total > 270.0 && a.bpm() > 112.0 && a.sure > 0.85 && b.sure > 0.85;
            for bars in if long { [8.0, 4.0] } else { [4.0, 2.0] } {
                let len = bars * 4.0 * a.period;
                let out_at = bar_before(&a, out.to + a.period / 2.0 - len);
                if out_at >= early {
                    return Some(Mix {
                        out_at,
                        in_at: bar_after(&b, (inn.from - 0.05).max(0.0)),
                        len,
                        tempo,
                        beat: Some(a.period),
                        bpm: shown,
                    });
                }
            }
        }
    }
    let len = plain.min(total / 6.0);
    let out_at = out.to - len;
    (out_at >= early && len >= 1.0).then(|| Mix {
        out_at,
        in_at: (inn.from - 0.05).max(0.0),
        len,
        tempo: 1.0,
        beat: None,
        bpm: shown,
    })
}

impl Mix {
    /// Geçiş yeri geride kaldıysa (sona sarıldıysa) sonraki vuruştan, daha kısa; artık sığmıyorsa None
    pub fn from_pos(&self, pos: f64) -> Option<Mix> {
        let ready = pos + READY;
        if ready <= self.out_at {
            return Some(*self);
        }
        let end = self.out_at + self.len;
        let Some(beat) = self.beat else {
            let len = end - ready;
            return (len >= 1.5).then(|| Mix {
                out_at: ready,
                len,
                ..*self
            });
        };
        let n = ((ready - self.out_at) / beat).ceil();
        let out_at = self.out_at + n * beat;
        let len = end - out_at;
        (len >= beat * 3.9).then(|| Mix {
            out_at,
            len,
            // ölçü başları yine denk gelsin: yeni parça da aynı sayıda vuruş ileriden başlar
            in_at: self.in_at + (n % 4.0) * beat * self.tempo,
            ..*self
        })
    }

    fn swap(&self) -> Option<(f32, f32)> {
        let beats = (self.len / self.beat?).round().max(1.0);
        // bas, ortaya en yakın vuruşta bir vuruş içinde el değiştirir
        Some((((beats / 2.0).round() / beats) as f32, (1.0 / beats) as f32))
    }

    pub fn out_lane(&self) -> Lane {
        Lane {
            incoming: false,
            at: self.out_at,
            len: self.len,
            swap: self.swap(),
        }
    }

    pub fn deck(&self) -> Deck {
        let len = self.len * self.tempo;
        Deck {
            at: self.in_at,
            glide: Glide {
                tempo: self.tempo,
                until: self.in_at + len,
                len: GLIDE,
            },
            lane: Lane {
                incoming: true,
                at: self.in_at,
                len,
                swap: self.swap(),
            },
        }
    }
}

/// (parça, dosya boyu, sonu mu): aynı parçanın başka kalitedeki dosyasında vuruşlar birkaç on ms kayabilir
type Key = (u64, usize, bool);

/// Son çözümlenen uçlar: sıra değişince çalan parçanın sonu yeniden çözülmesin
static KNOWN: Mutex<Vec<(Key, Edge)>> = Mutex::new(Vec::new());

/// `tail`: parçanın süresi verilirse sonu, verilmezse başı çözümlenir
pub fn edge_of(clip: &Clip, tail: Option<f64>) -> Option<Edge> {
    let key = (clip.id, clip.data.len(), tail.is_some());
    let known = KNOWN.lock().unwrap().iter().find(|x| x.0 == key).map(|x| x.1);
    if known.is_some() {
        return known;
    }
    let from = tail.map_or(0.0, |total| (total - SPAN).max(0.0));
    let (mono, rate, at) = crate::audio::decode_part(&clip.data, from, SPAN + 5.0)?;
    let e = edge(&mono, rate, at);
    let mut v = KNOWN.lock().unwrap();
    v.push((key, e));
    let extra = v.len().saturating_sub(8);
    v.drain(..extra);
    Some(e)
}

/// Çalan ve sıradaki parçadan geçiş planı (birkaç saniye sürebilir: arka planda çağır)
pub fn prepare(out: &Clip, total: f64, inn: &Clip, plain: f64) -> Option<Mix> {
    let long_enough = |c: &Clip| c.dur.map_or(true, |d| d.as_secs_f64() > 40.0);
    if !long_enough(out) || !long_enough(inn) {
        return None;
    }
    let (a, b) = (edge_of(out, Some(total))?, edge_of(inn, None)?);
    plan(&a, &b, total, plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beat::tests::drums;

    fn grid(bpm: f64, first: f64) -> Option<Grid> {
        Some(Grid {
            period: 60.0 / bpm,
            first,
            sure: 1.0,
        })
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn beats_and_bars_line_up() {
        let out = Edge {
            grid: grid(126.0, 150.0),
            from: 128.0,
            to: 197.0,
        };
        let inn = Edge {
            grid: grid(123.0, 0.4),
            from: 0.3,
            to: 70.0,
        };
        let m = plan(&out, &inn, 200.0, 5.0).unwrap();
        let t = 60.0 / 126.0;
        assert!(near(m.beat.unwrap(), t) && near(m.len, 16.0 * t));
        // yeni parça eskisinin temposunda: 126/123
        assert!((m.tempo - 126.0 / 123.0).abs() < 1e-9);
        // ölçü başında başlar, müzik bitmeden biter
        let bars = (m.out_at - 150.0) / (4.0 * t);
        assert!(near(bars, bars.round()));
        assert!(m.out_at + m.len <= 197.0 + t && m.out_at + m.len > 197.0 - 4.0 * t);
        assert!(near(m.in_at, 0.4));
        // bas tam ortada, vuruşun üstünde değişir
        let (at, w) = m.out_lane().swap.unwrap();
        assert_eq!((at, w), (0.5, 1.0 / 16.0));
        let d = m.deck();
        assert!(near(d.lane.len, m.len * m.tempo) && near(d.glide.until, m.in_at + d.lane.len));
    }

    #[test]
    fn late_start_keeps_the_bars_together() {
        let m = Mix {
            out_at: 100.0,
            in_at: 2.0,
            len: 8.0,
            tempo: 1.05,
            beat: Some(0.5),
            bpm: (120.0, 126.0),
        };
        assert_eq!(m.from_pos(50.0), Some(m));
        assert_eq!(m.from_pos(99.0), Some(m));
        // 101,3'e sarıldı: 4. vuruş (102) → aynı ölçü yeri
        let l = m.from_pos(101.3).unwrap();
        assert!(near(l.out_at, 102.0) && near(l.len, 6.0) && near(l.in_at, 2.0));
        // 5. vuruş: yeni parça da bir vuruş ileriden
        let l = m.from_pos(102.0).unwrap();
        assert!(near(l.out_at, 102.5) && near(l.in_at, 2.0 + 0.5 * 1.05));
        assert_eq!(m.from_pos(106.0), None);
        let plain = Mix { beat: None, ..m };
        assert!(near(plain.from_pos(103.0).unwrap().len, 8.0 - 3.0 - READY));
        assert_eq!(plain.from_pos(107.0), None);
    }

    #[test]
    fn far_tempos_get_a_plain_fade_and_folds_match() {
        let e = |bpm: f64| Edge {
            grid: grid(bpm, 0.2),
            from: 0.2,
            to: 180.0,
        };
        assert!(plan(&e(126.0), &e(100.0), 185.0, 5.0).unwrap().beat.is_none());
        // 80 ile 156: 80'in iki katı 160, fark %2,6
        let m = plan(&e(80.0), &e(156.0), 185.0, 5.0).unwrap();
        assert!(m.beat.is_some() && (m.tempo - 160.0 / 156.0).abs() < 1e-9);
        let unsure = Edge {
            grid: e(126.0).grid.map(|g| Grid { sure: 0.3, ..g }),
            ..e(126.0)
        };
        let m = plan(&unsure, &e(126.0), 185.0, 5.0).unwrap();
        assert!(m.beat.is_none() && near(m.len, 5.0) && near(m.out_at, 175.0));
        assert_eq!(m.bpm.0, 0.0);
    }

    #[test]
    fn edges_find_where_the_music_is() {
        let rate = 44_100;
        // 0,8 sn sessizlik + davul; sonda 6 sn sessizlik
        let mut v = drums(124.0, 0.8, 50.0, rate);
        v.extend(vec![0.0; rate as usize * 6]);
        let e = edge(&v, rate, 100.0);
        assert!((e.from - 100.8).abs() < 0.11, "{}", e.from);
        assert!((e.to - 150.0).abs() < 0.8, "{}", e.to);
        let g = e.grid.unwrap();
        assert!((g.bpm() - 124.0).abs() < 0.05);
        let bars = (g.first - 100.8) / (4.0 * g.period);
        assert!((bars - bars.round()).abs() < 0.02, "{bars}");
        // sönerek biten parça: geçiş sönmenin üstüne biner
        let n = v.len();
        for (i, x) in v.iter_mut().enumerate() {
            let left = (n - i) as f32 / rate as f32 - 6.0;
            *x *= (left / 12.0).clamp(0.0, 1.0).powi(2);
        }
        let e = edge(&v, rate, 0.0);
        assert!(e.to > 40.0 && e.to < 47.0, "{}", e.to);
    }
}
