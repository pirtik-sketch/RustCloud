//! Rust, util.rs, bağımlılıksız saf yardımcılar — `rustc --test src/util.rs` ile tek başına test edilir

/// `key="value"` biçimindeki bir özniteliği okur (HTML tag'i veya HLS satırı).
pub fn attr(s: &str, key: &str) -> Option<String> {
    let pat = format!("{key}=\"");
    let start = s.find(&pat)? + pat.len();
    let len = s[start..].find('"')?;
    Some(s[start..start + len].to_owned())
}

/// soundcloud.com ana sayfasındaki sndcdn JS bundle adresleri.
pub fn script_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("<script") {
        rest = &rest[i + 7..];
        let end = rest.find('>').unwrap_or(rest.len());
        if let Some(src) = attr(&rest[..end], "src") {
            if src.contains("sndcdn.com") && src.ends_with(".js") {
                out.push(src);
            }
        }
        rest = &rest[end..];
    }
    out
}

/// JS bundle içinden 32 karakterlik client_id'yi bulur (`client_id:"…"` veya `client_id=…`).
pub fn find_client_id(js: &str) -> Option<String> {
    let mut from = 0;
    while let Some(p) = js[from..].find("client_id") {
        let start = from + p + "client_id".len();
        let tail = js[start..].trim_start_matches([':', '=', '"', ' ']);
        let id: String = tail.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if id.len() == 32 {
            return Some(id);
        }
        from = start;
    }
    None
}

/// HLS playlist içindeki göreli URI'yi playlist adresine göre çözer.
pub fn join_url(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_owned();
    }
    let base = base.split('?').next().unwrap_or(base);
    if rel.starts_with('/') {
        if let Some(scheme_end) = base.find("://") {
            let host_start = scheme_end + 3;
            let host_end = base[host_start..]
                .find('/')
                .map(|p| host_start + p)
                .unwrap_or(base.len());
            return format!("{}{}", &base[..host_end], rel);
        }
    }
    match base.rfind('/') {
        Some(p) => format!("{}/{}", &base[..p], rel),
        None => rel.to_owned(),
    }
}

#[derive(Debug, PartialEq)]
pub struct MediaPlaylist {
    /// fMP4 init segmenti (#EXT-X-MAP)
    pub init: Option<String>,
    pub segments: Vec<String>,
}

/// Master playlist ise ilk varyantın URI'sini döner.
pub fn master_variant(text: &str) -> Option<String> {
    if !text.contains("#EXT-X-STREAM-INF") {
        return None;
    }
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
}

pub fn parse_media_playlist(text: &str) -> Result<MediaPlaylist, String> {
    let mut init = None;
    let mut segments = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            if !rest.contains("METHOD=NONE") {
                return Err("şifreli HLS (DRM) desteklenmiyor".into());
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            init = attr(rest, "URI");
        } else if !line.starts_with('#') {
            segments.push(line.to_owned());
        }
    }
    if segments.is_empty() {
        return Err("HLS playlist'te segment yok".into());
    }
    Ok(MediaPlaylist { init, segments })
}

/// Widevine (ctr-encrypted-hls) playlist'i: init, segmentler, PSSH kutusu ve anahtar kimliği.
pub struct DrmPlaylist {
    pub init: Option<String>,
    pub segments: Vec<String>,
    pub pssh: Vec<u8>,
    pub key_id: Vec<u8>,
}

fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err("geçersiz base64".into()),
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    let d = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    if d.is_empty() || d.len() % 2 != 0 {
        return None;
    }
    (0..d.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&d[i..i + 2], 16).ok())
        .collect()
}

/// `ctr-encrypted-hls` playlist'i: Widevine EXT-X-KEY satırından PSSH ve KEYID'yi çıkarır.
pub fn parse_drm_playlist(text: &str) -> Result<DrmPlaylist, String> {
    if !text.trim_start().starts_with("#EXTM3U") {
        return Err("HLS playlist değil".into());
    }
    let mut init = None;
    let mut segments = Vec::new();
    let mut pssh: Option<Vec<u8>> = None;
    let mut key_id = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            let format = attr(rest, "KEYFORMAT").unwrap_or_default();
            if format.eq_ignore_ascii_case("urn:uuid:edef8ba9-79d6-4ace-a3c8-27dcd51d21ed") {
                let uri = attr(rest, "URI").ok_or("Widevine anahtar URI yok")?;
                let (_, b64) = uri.split_once(";base64,").ok_or("Widevine PSSH data-uri değil")?;
                let decoded = b64_decode(b64.trim())?;
                if pssh.is_none() {
                    pssh = Some(decoded);
                }
                if let Some(k) = rest
                    .split(',')
                    .find_map(|p| p.trim().strip_prefix("KEYID="))
                    .and_then(|k| hex_bytes(k.trim_matches('"')))
                {
                    if k.len() == 16 {
                        key_id = k;
                    }
                }
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            init = attr(rest, "URI");
        } else if !line.starts_with('#') {
            segments.push(line.to_owned());
        }
    }
    let pssh = pssh.ok_or("playlist Widevine anahtarı içermiyor")?;
    if segments.is_empty() {
        return Err("HLS playlist'te segment yok".into());
    }
    Ok(DrmPlaylist {
        init,
        segments,
        pssh,
        key_id,
    })
}

/// Transcoding seçimi: AAC HLS > progressive MP3 > HLS MP3 > şifreli AAC. Opus elenir.
pub fn stream_score(protocol: &str, mime: &str, preset: &str, snipped: bool) -> Option<i32> {
    let protocol = protocol.to_ascii_lowercase();
    let mime = mime.to_ascii_lowercase();
    if protocol.contains("encrypted") && protocol != "ctr-encrypted-hls" {
        return None;
    }
    if mime.contains("ogg") || mime.contains("opus") {
        return None;
    }
    let aac = mime.contains("mp4") || mime.contains("aac");
    let mp3 = mime.contains("mpeg");
    let mut score = match protocol.as_str() {
        "hls" if aac => 30,
        "progressive" if mp3 => 28,
        "ctr-encrypted-hls" if aac => 24,
        "hls" if mp3 => 20,
        "progressive" => 10,
        _ => return None,
    };
    if preset.contains("160") {
        score += 3;
    }
    if snipped {
        score -= 100;
    }
    Some(score)
}

/// Dalga formu örneklerini `n` kovaya indirger (her kovada maksimum).
pub fn downsample_max(samples: &[f32], n: usize) -> Vec<f32> {
    if samples.is_empty() || n == 0 {
        return Vec::new();
    }
    let n = n.min(samples.len());
    (0..n)
        .map(|b| {
            let a = b * samples.len() / n;
            let e = ((b + 1) * samples.len() / n).clamp(a + 1, samples.len());
            samples[a..e].iter().copied().fold(0.0, f32::max)
        })
        .collect()
}

pub fn fmt_time(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn fmt_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}

/// Kullanıcının yapıştırdığı oturum anahtarını temizler.
/// Kabul eder: `2-123456-...`, `OAuth 2-...`, `oauth_token=2-...; diğer=...`, tırnaklı hali.
pub fn normalize_token(input: &str) -> Option<String> {
    let mut t = input.trim();
    if let Some(i) = t.find("oauth_token=") {
        t = &t[i + "oauth_token=".len()..];
    }
    t = t.split(';').next().unwrap_or(t).trim();
    t = t.strip_prefix("OAuth ").unwrap_or(t).trim();
    t = t.trim_matches(|c| c == '"' || c == '\'' || c == ' ');
    let ok = t.len() >= 10
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    ok.then(|| t.to_owned())
}

/// URL'den bir sorgu parametresini çıkarır (next_href içindeki eski client_id için).
pub fn strip_query_param(url: &str, key: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|kv| !kv.is_empty() && kv.split('=').next() != Some(key))
        .collect();
    if kept.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", kept.join("&"))
    }
}

/// "v0.10.2" > "0.9.9" gibi sayısal karşılaştırma; ayrıştırılamazsa false.
pub fn version_newer(latest: &str, current: &str) -> bool {
    fn parts(v: &str) -> Option<Vec<u64>> {
        v.trim()
            .trim_start_matches(['v', 'V'])
            .split(['.', '-', '+'])
            .take(3)
            .map(|p| p.parse().ok())
            .collect()
    }
    match (parts(latest), parts(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Sıradaki çalınabilir parçanın indeksi. Tekrar-tek modu çağıran tarafından ele alınır.
pub fn pick_next(playable: &[bool], cur: usize, repeat_all: bool) -> Option<usize> {
    let after = (cur + 1..playable.len()).find(|&i| playable[i]);
    after.or_else(|| {
        repeat_all
            .then(|| (0..cur.min(playable.len())).find(|&i| playable[i]))
            .flatten()
    })
}

/// xorshift64: küçük, bağımlılıksız rastgele sayı
pub fn next_rand(rng: &mut u64) -> u64 {
    *rng ^= *rng << 13;
    *rng ^= *rng >> 7;
    *rng ^= *rng << 17;
    *rng
}

/// Fisher–Yates karıştırma
pub fn shuffle<T>(v: &mut [T], rng: &mut u64) {
    for i in (1..v.len()).rev() {
        v.swap(i, (next_rand(rng) % (i as u64 + 1)) as usize);
    }
}

/// Gün numarası (1970'ten beri) → (yıl, ay, gün)
pub fn civil(days: i64) -> (i64, u32, u32) {
    // Howard Hinnant: civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m as u32, d as u32)
}

/// Unix saniyesi → "2026-12-28" (UTC)
pub fn date_of(unix: i64) -> String {
    let (y, m, d) = civil(unix.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Binlik ayraçlı sayı: 18.420 (İngilizcede 18,420)
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let sep = if crate::i18n::en() { ',' } else { '.' };
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

/// Hann pencereli FFT büyüklükleri (ilk n/2 kova). `input.len()` 2'nin kuvveti olmalı.
pub fn fft_magnitudes(input: &[f32]) -> Vec<f32> {
    let n = input.len();
    if n < 2 || !n.is_power_of_two() {
        return Vec::new();
    }
    let mut re: Vec<f32> = input
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n - 1) as f32).cos();
            x * w
        })
        .collect();
    let mut im = vec![0.0f32; n];
    // bit-reversal
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let a = start + k;
                let b = a + len / 2;
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
    (0..n / 2)
        .map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt())
        .collect()
}

/// FFT büyüklüklerini logaritmik aralıklı `bands` banda böler; 0..1 (−60 dB … 0 dB).
pub fn spectrum_bands(mags: &[f32], rate: u32, bands: usize) -> Vec<f32> {
    if mags.is_empty() || bands == 0 || rate == 0 {
        return vec![0.0; bands];
    }
    let n = mags.len() * 2;
    let hz_per_bin = rate as f32 / n as f32;
    let lo = 40.0f32;
    let hi = (rate as f32 / 2.0).min(16_000.0).max(lo * 2.0);
    let norm = n as f32 / 4.0; // Hann penceresi tam ölçekli sinüs ≈ n/4
    (0..bands)
        .map(|b| {
            let f0 = lo * (hi / lo).powf(b as f32 / bands as f32);
            let f1 = lo * (hi / lo).powf((b + 1) as f32 / bands as f32);
            let k0 = ((f0 / hz_per_bin) as usize).min(mags.len() - 1);
            let k1 = ((f1 / hz_per_bin).ceil() as usize).clamp(k0 + 1, mags.len());
            let m = mags[k0..k1].iter().copied().fold(0.0f32, f32::max) / norm;
            let db = 20.0 * m.max(1e-6).log10();
            ((db + 60.0) / 60.0).clamp(0.0, 1.0)
        })
        .collect()
}

/// RBJ peaking EQ katsayıları: (b0, b1, b2, a1, a2), a0'a normalize.
pub fn peaking_coeffs(freq: f32, gain_db: f32, q: f32, rate: f32) -> [f32; 5] {
    let a = 10f32.powf(gain_db / 40.0);
    let w0 = 2.0 * std::f32::consts::PI * freq / rate;
    let (sin, cos) = w0.sin_cos();
    let alpha = sin / (2.0 * q);
    let a0 = 1.0 + alpha / a;
    [
        (1.0 + alpha * a) / a0,
        (-2.0 * cos) / a0,
        (1.0 - alpha * a) / a0,
        (-2.0 * cos) / a0,
        (1.0 - alpha / a) / a0,
    ]
}

/// "aac_160k" → "AAC 160", "mp3_1_0" → "MP3"
pub fn format_badge(preset: &str, protocol: &str) -> String {
    let p = preset.to_ascii_lowercase();
    let codec = if p.starts_with("aac") {
        "AAC"
    } else if p.starts_with("mp3") {
        "MP3"
    } else if p.starts_with("opus") {
        "OPUS"
    } else if protocol.contains("hls") {
        "HLS"
    } else {
        "MP3"
    };
    let kbps: String = p
        .split('_')
        .skip(1)
        .find_map(|part| {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            (digits.len() >= 2).then_some(digits)
        })
        .unwrap_or_default();
    if kbps.is_empty() {
        codec.to_owned()
    } else {
        format!("{codec} {kbps}")
    }
}

/// "2026-12-03T10:00:00Z" → unix saniye (UTC). Ayrıştırılamazsa None.
pub fn iso_to_unix(iso: &str) -> Option<i64> {
    let b = iso.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |a: usize, n: usize| iso.get(a..a + n)?.parse::<i64>().ok();
    let (y, m, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (hh, mm, ss) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    // Howard Hinnant: days_from_civil
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// Geçen süre (saniye) → (sayı, birim): 0 az önce, 1 dakika, 2 saat, 3 gün, 4 hafta, 5 ay, 6 yıl
pub fn ago_parts(secs: i64) -> (i64, u8) {
    let s = secs.max(0);
    match s {
        0..=59 => (0, 0),
        60..=3599 => (s / 60, 1),
        3600..=86_399 => (s / 3600, 2),
        86_400..=604_799 => (s / 86_400, 3),
        604_800..=2_591_999 => (s / 604_800, 4),
        2_592_000..=31_535_999 => (s / 2_592_000, 5),
        _ => (s / 31_536_000, 6),
    }
}

/// MD5 özeti, küçük harf onaltılık (Last.fm imzası için; güvenlik amaçlı değil)
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15,
        21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64)
        .map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32)
        .collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    for block in msg.chunks_exact(64) {
        let m: Vec<u32> = block
            .chunks_exact(4)
            .map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
            .collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0]
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// SoundCloud başlığından (sanatçı, parça) çıkar: "Sanatçı - Parça" biçimi yoksa yükleyen sanatçı sayılır
pub fn split_artist_title(title: &str, uploader: &str) -> (String, String) {
    for sep in [" - ", " – ", " — "] {
        if let Some((a, t)) = title.split_once(sep) {
            let (a, t) = (a.trim(), t.trim());
            if !a.is_empty() && !t.is_empty() {
                return (a.to_owned(), t.to_owned());
            }
        }
    }
    (uploader.trim().to_owned(), title.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_id_both_forms() {
        let id = "abcdefghijklmnopqrstuvwxyzABCDEF";
        assert_eq!(
            find_client_id(&format!("x,client_id:\"{id}\",y")).as_deref(),
            Some(id)
        );
        assert_eq!(
            find_client_id(&format!("?client_id={id}&a=1")).as_deref(),
            Some(id)
        );
        assert_eq!(find_client_id("client_id:\"short\" nothing"), None);
        // ilk eşleşme kısa ise sonrakine devam etmeli
        assert_eq!(
            find_client_id(&format!("client_id:e,client_id:\"{id}\"")).as_deref(),
            Some(id)
        );
    }

    #[test]
    fn scripts_from_html() {
        let html = r#"<script>var a=1</script><script crossorigin src="https://a-v2.sndcdn.com/assets/0-abc.js"></script><script src="https://other.com/x.js"></script><script crossorigin src="https://a-v2.sndcdn.com/assets/50-def.js"></script>"#;
        assert_eq!(
            script_urls(html),
            vec![
                "https://a-v2.sndcdn.com/assets/0-abc.js".to_string(),
                "https://a-v2.sndcdn.com/assets/50-def.js".to_string()
            ]
        );
    }

    #[test]
    fn url_join() {
        let base = "https://cf-hls-media.sndcdn.com/playlist/abc/aac_160k/v2/playlist.m3u8?Policy=x";
        assert_eq!(join_url(base, "https://x.com/a.m4s"), "https://x.com/a.m4s");
        assert_eq!(
            join_url(base, "/media/1.m4s"),
            "https://cf-hls-media.sndcdn.com/media/1.m4s"
        );
        assert_eq!(
            join_url(base, "seg1.m4s"),
            "https://cf-hls-media.sndcdn.com/playlist/abc/aac_160k/v2/seg1.m4s"
        );
    }

    #[test]
    fn playlist_parse() {
        let text = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:10.0,\nseg0.m4s\n#EXTINF:10.0,\nseg1.m4s\n#EXT-X-ENDLIST\n";
        let pl = parse_media_playlist(text).unwrap();
        assert_eq!(pl.init.as_deref(), Some("init.mp4"));
        assert_eq!(pl.segments, vec!["seg0.m4s", "seg1.m4s"]);

        let enc = "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"k\"\n#EXTINF:10,\na.m4s\n";
        assert!(parse_media_playlist(enc).is_err());
        let none = "#EXTM3U\n#EXT-X-KEY:METHOD=NONE\n#EXTINF:10,\na.m4s\n";
        assert!(parse_media_playlist(none).is_ok());
        assert!(parse_media_playlist("#EXTM3U\n").is_err());
    }

    #[test]
    fn master() {
        let m = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=160000\nvariant/playlist.m3u8\n";
        assert_eq!(master_variant(m).as_deref(), Some("variant/playlist.m3u8"));
        assert_eq!(master_variant("#EXTM3U\n#EXTINF:1,\na\n"), None);
    }

    #[test]
    fn scoring() {
        let aac = stream_score("hls", "audio/mp4; codecs=\"mp4a.40.2\"", "aac_160k", false).unwrap();
        let mp3p = stream_score("progressive", "audio/mpeg", "mp3_1_0", false).unwrap();
        let mp3h = stream_score("hls", "audio/mpeg", "mp3_1_0", false).unwrap();
        assert!(aac > mp3p && mp3p > mp3h);
        let drm = stream_score("ctr-encrypted-hls", "audio/mp4", "aac_160k", false).unwrap();
        assert!(drm < aac && drm > mp3h);
        assert_eq!(
            stream_score("cbc-encrypted-hls", "audio/mp4", "aac_160k", false),
            None
        );
        assert_eq!(
            stream_score("hls", "audio/ogg; codecs=\"opus\"", "opus_0_0", false),
            None
        );
        assert!(stream_score("hls", "audio/mp4", "aac_160k", true).unwrap() < mp3h);
    }

    #[test]
    fn downsample() {
        assert_eq!(downsample_max(&[0.1, 0.9, 0.2, 0.4], 2), vec![0.9, 0.4]);
        assert_eq!(downsample_max(&[0.5], 10), vec![0.5]);
        assert!(downsample_max(&[], 4).is_empty());
    }

    #[test]
    fn formatting() {
        assert_eq!(fmt_time(0), "0:00");
        assert_eq!(fmt_time(65_000), "1:05");
        assert_eq!(fmt_time(3_725_000), "1:02:05");
        assert_eq!(fmt_count(999), "999");
        assert_eq!(fmt_count(1_250), "1.2K");
        assert_eq!(fmt_count(3_400_000), "3.4M");
    }

    #[test]
    fn token_forms() {
        let t = "2-123456-987654321-AbCdEfGhIjKlMn";
        assert_eq!(normalize_token(t).as_deref(), Some(t));
        assert_eq!(normalize_token(&format!("  OAuth {t} ")).as_deref(), Some(t));
        assert_eq!(
            normalize_token(&format!("a=1; oauth_token={t}; sc_anonymous_id=x")).as_deref(),
            Some(t)
        );
        assert_eq!(normalize_token(&format!("\"{t}\"")).as_deref(), Some(t));
        assert_eq!(normalize_token("kısa"), None);
        assert_eq!(normalize_token("bir şey yanlış <script>"), None);
    }

    #[test]
    fn strip_param() {
        assert_eq!(
            strip_query_param("https://a/b?offset=x&client_id=abc&limit=50", "client_id"),
            "https://a/b?offset=x&limit=50"
        );
        assert_eq!(
            strip_query_param("https://a/b?client_id=abc", "client_id"),
            "https://a/b"
        );
        assert_eq!(strip_query_param("https://a/b", "client_id"), "https://a/b");
    }

    #[test]
    fn versions() {
        assert!(version_newer("v0.3.0", "0.2.1"));
        assert!(version_newer("v0.10.0", "0.9.9"));
        assert!(!version_newer("v0.2.1", "0.2.1"));
        assert!(!version_newer("v0.2.0", "0.2.1"));
        assert!(!version_newer("nightly", "0.2.1"));
    }

    #[test]
    fn next_pick() {
        let p = [true, false, true, true];
        assert_eq!(pick_next(&p, 0, false), Some(2));
        assert_eq!(pick_next(&p, 3, false), None);
        assert_eq!(pick_next(&p, 3, true), Some(0));
        assert_eq!(pick_next(&[true], 0, true), None);
        assert_eq!(pick_next(&[], 0, true), None);
    }

    #[test]
    fn shuffle_keeps_items_and_moves_them() {
        let mut v: Vec<u32> = (0..50).collect();
        let mut rng = 12345;
        shuffle(&mut v, &mut rng);
        assert_ne!(v, (0..50).collect::<Vec<_>>());
        v.sort();
        assert_eq!(v, (0..50).collect::<Vec<_>>());
        shuffle::<u8>(&mut [], &mut rng);
    }

    #[test]
    fn dates() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(951_868_800), "2000-03-01");
        assert_eq!(
            date_of(iso_to_unix("2026-12-28T04:43:00Z").unwrap()),
            "2026-12-28"
        );
        assert_eq!(date_of(-1), "1969-12-31");
    }

    #[test]
    fn fft_peak() {
        let n = 1024;
        let k = 37;
        let x: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * k as f32 * i as f32 / n as f32).sin())
            .collect();
        let m = fft_magnitudes(&x);
        assert_eq!(m.len(), n / 2);
        let peak = m
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap()
            .0;
        assert_eq!(peak, k);
        // tam ölçekli sinüs ≈ 0 dB → en yüksek bant 1'e yakın
        let bands = spectrum_bands(&m, 44_100, 24);
        assert!(bands.iter().copied().fold(0.0, f32::max) > 0.9);
        assert!(fft_magnitudes(&[0.0; 1000]).is_empty());
    }

    #[test]
    fn eq_identity_at_zero_gain() {
        let c = peaking_coeffs(1000.0, 0.0, 1.41, 44_100.0);
        assert!((c[0] - 1.0).abs() < 1e-5);
        assert!((c[1] - c[3]).abs() < 1e-5 && (c[2] - c[4]).abs() < 1e-5);
    }

    #[test]
    fn badges() {
        assert_eq!(format_badge("aac_160k", "hls"), "AAC 160");
        assert_eq!(format_badge("mp3_1_0", "progressive"), "MP3");
        assert_eq!(format_badge("mp3_128", "progressive"), "MP3 128");
    }

    #[test]
    fn time_ago() {
        assert_eq!(iso_to_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(iso_to_unix("2000-03-01T00:00:00Z"), Some(951_868_800));
        assert_eq!(iso_to_unix("2026/12/03"), None);
        assert_eq!(ago_parts(30), (0, 0));
        assert_eq!(ago_parts(5 * 86_400), (5, 3));
        assert_eq!(ago_parts(3 * 604_800), (3, 4));
        assert_eq!(ago_parts(400 * 86_400), (1, 6));
    }

    #[test]
    fn md5_known_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
        let long = "a".repeat(200);
        assert_eq!(md5_hex(long.as_bytes()).len(), 32);
    }

    #[test]
    fn artist_title_split() {
        assert_eq!(
            split_artist_title("Sematary - Raging Wolf", "x"),
            ("Sematary".into(), "Raging Wolf".into())
        );
        assert_eq!(
            split_artist_title("Just a beat", "producer"),
            ("producer".into(), "Just a beat".into())
        );
    }
}
