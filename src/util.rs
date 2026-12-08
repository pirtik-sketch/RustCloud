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

/// Transcoding seçimi: AAC HLS > progressive MP3 > HLS MP3. Şifreli ve Opus elenir.
pub fn stream_score(protocol: &str, mime: &str, preset: &str, snipped: bool) -> Option<i32> {
    let protocol = protocol.to_ascii_lowercase();
    let mime = mime.to_ascii_lowercase();
    if protocol.contains("encrypted") || mime.contains("ogg") || mime.contains("opus") {
        return None;
    }
    let aac = mime.contains("mp4") || mime.contains("aac");
    let mp3 = mime.contains("mpeg");
    let mut score = match protocol.as_str() {
        "hls" if aac => 30,
        "progressive" if mp3 => 28,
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
        assert_eq!(
            stream_score("ctr-encrypted-hls", "audio/mp4", "aac_160k", false),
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
}
