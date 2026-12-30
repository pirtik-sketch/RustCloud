//! Rust, newyear.rs, yılbaşı gecesinin zaman çizelgesi — geri sayım, gece yarısı gösterisi, sabaha kadar süren fişekler

use crate::util::{civil, days_from_civil};

const DAY: f64 = 86_400.0;
/// Geri sayım son bu kadar saniyede görünür
pub const COUNTDOWN: f64 = 3_600.0;
/// Büyük sayılarla sayılan son saniyeler
pub const LAST: f64 = 10.0;
/// Öndeki gösterinin uzunluğu, sn
pub const SHOW: f64 = 24.0;
/// Fişekler 1 Ocak'ta bu saate kadar arkada sürer
const UNTIL: f64 = 6.0 * 3_600.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    /// yeni yıla kalan saniye (en çok bir saat)
    Countdown(f64),
    /// gece yarısından beri geçen saniye, 1 Ocak boyunca
    FirstDay(f64),
}

/// `local`: yerel saat (unix sn + dilim farkı). Yaklaşan ya da yeni başlayan yıl ve gecenin neresinde olduğumuz
pub fn phase(local: f64) -> Option<(i64, Phase)> {
    let day = (local / DAY).floor();
    let clock = local - day * DAY;
    match civil(day as i64) {
        (y, 12, 31) if DAY - clock <= COUNTDOWN => Some((y + 1, Phase::Countdown(DAY - clock))),
        (y, 1, 1) => Some((y, Phase::FirstDay(clock))),
        _ => None,
    }
}

/// İki bakış arasında gece yarısı geçildi mi? Uyandırılan bilgisayarda ya da saat ayarlanınca haber verilmez
pub fn turned(before: f64, now: f64) -> Option<i64> {
    match (phase(before), phase(now)) {
        (Some((_, Phase::Countdown(_))), Some((year, Phase::FirstDay(since)))) => {
            (since < 60.0).then_some(year)
        }
        _ => None,
    }
}

/// `year` yılının yerel saatle başladığı an
pub fn start_of(year: i64) -> f64 {
    days_from_civil(year, 1, 1) as f64 * DAY
}

/// Provada sayılacak yıl: ocakta içinde bulunduğumuz, öbür aylarda gelecek yıl
pub fn rehearsal_year(local: f64) -> i64 {
    let (y, m, _) = civil((local / DAY).floor() as i64);
    if m == 1 {
        y
    } else {
        y + 1
    }
}

/// Arkadaki fişeklerin sıklığı (sn); gece bitince None
pub fn night_gap(since: f64) -> Option<f32> {
    if since < 0.0 {
        return None;
    }
    if since < 600.0 {
        Some(1.0)
    } else if since < 3_600.0 {
        Some(2.6)
    } else {
        (since < UNTIL).then_some(6.0)
    }
}

/// "12:34" ya da son dakikada "42"
pub fn left_text(secs: f64) -> String {
    let s = secs.ceil().max(0.0) as u64;
    if s >= 60 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::iso_to_unix;

    fn at(s: &str) -> f64 {
        iso_to_unix(s).unwrap() as f64
    }

    #[test]
    fn the_night_runs_from_countdown_to_first_day() {
        assert_eq!(phase(at("2026-12-31T22:59:59Z")), None);
        assert_eq!(
            phase(at("2026-12-31T23:00:00Z")),
            Some((2027, Phase::Countdown(3600.0)))
        );
        assert_eq!(
            phase(at("2026-12-31T23:59:55Z") + 0.5),
            Some((2027, Phase::Countdown(4.5)))
        );
        assert_eq!(
            phase(at("2027-01-01T00:00:00Z")),
            Some((2027, Phase::FirstDay(0.0)))
        );
        assert_eq!(
            phase(at("2027-01-01T23:00:00Z")),
            Some((2027, Phase::FirstDay(82_800.0)))
        );
        assert_eq!(phase(at("2027-01-02T00:00:00Z")), None);
        assert_eq!(start_of(2027), at("2027-01-01T00:00:00Z"));
    }

    #[test]
    fn midnight_is_noticed_once() {
        let zero = at("2027-01-01T00:00:00Z");
        assert_eq!(turned(zero - 0.2, zero + 0.1), Some(2027));
        assert_eq!(turned(zero + 0.1, zero + 0.4), None);
        assert_eq!(turned(zero - 0.5, zero - 0.2), None);
        // 23:30'da uyutulup sabah açıldı
        assert_eq!(turned(zero - 1800.0, zero + 30_000.0), None);
        assert_eq!(turned(zero - 90_000.0, zero + 1.0), None);
    }

    #[test]
    fn rehearsal_counts_the_next_new_year() {
        assert_eq!(rehearsal_year(at("2026-12-31T10:00:00Z")), 2027);
        assert_eq!(rehearsal_year(at("2027-01-01T10:00:00Z")), 2027);
        assert_eq!(rehearsal_year(at("2027-06-05T10:00:00Z")), 2028);
    }

    #[test]
    fn fireworks_thin_out_until_the_morning() {
        assert_eq!(night_gap(-1.0), None);
        assert!(night_gap(10.0).unwrap() < night_gap(700.0).unwrap());
        assert!(night_gap(700.0).unwrap() < night_gap(5_000.0).unwrap());
        assert_eq!(night_gap(UNTIL), None);
    }

    #[test]
    fn countdown_text() {
        assert_eq!(left_text(3600.0), "60:00");
        assert_eq!(left_text(61.2), "1:02");
        assert_eq!(left_text(59.4), "1:00");
        assert_eq!(left_text(58.9), "59");
        assert_eq!(left_text(9.1), "10");
        assert_eq!(left_text(0.2), "1");
    }
}
