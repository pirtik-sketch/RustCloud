//! Rust, yt/stream.rs, YouTube'daki sesin indirilmesi — oynatıcı adresi sorulur, AAC dosyası parça parça iner.
//! YouTube dağıttığı ziyaretçi kimliklerinin bir kısmına dosyanın ilk MB'ından sonrasını vermez: o zaman yeni kimlikle
//! yeniden sorulur, olmazsa aynı ses kısa HLS parçalarından toplanır. Şifreli yayınlara dokunulmaz.

use super::{Yt, CONSENT, ORIGIN};
use crate::sc::{Res, Track};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

const WORKERS: usize = 4;
/// Bir istekte alınan parça; ilk parça YouTube'un herkese verdiği kadardır
const PART: u64 = 1 << 20;
const SIZE_MAX: u64 = 512 << 20;
/// Yeni ziyaretçi kimliğiyle en çok bu kadar deneme
const TRIES: usize = 4;

/// Oynatıcıya kendini tanıtan istemci
struct Client {
    name: &'static str,
    id: &'static str,
    version: &'static str,
    agent: &'static str,
    model: &'static str,
    os: (&'static str, &'static str),
}

/// Adresleri şifresiz ve tam veren oynatıcılar; ikincisi çocuk şarkılarını da çalar
const CLIENTS: [Client; 2] = [
    Client {
        name: "VISIONOS",
        id: "101",
        version: "1.02",
        agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
        model: "RealityDevice17,1",
        os: ("visionOS", "26.5.23O471"),
    },
    Client {
        name: "IOS_PRODUCER",
        id: "92",
        version: "0.147.945",
        agent: "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        model: "iPhone16,2",
        os: ("iPhone", "18.3.2.22D82"),
    },
];

/// Dosyanın bir bölümü: baytları ve saniyeleri
#[derive(Debug, PartialEq, Clone, Copy)]
struct Piece {
    at: u64,
    len: u64,
    from: f64,
    secs: f64,
}

/// İndirilmeye hazır ses dosyası
pub struct File {
    video: String,
    url: String,
    agent: &'static str,
    size: u64,
    /// başlık (init) ve bölüm dizininin baytları
    head: Option<(u64, u64)>,
    hls: Option<String>,
}

enum Trouble {
    /// kimlik geri çevrildi: başkasıyla denenebilir
    Refused(String),
    Other(String),
}

impl Trouble {
    fn text(self) -> String {
        match self {
            Trouble::Refused(s) | Trouble::Other(s) => s,
        }
    }
}

fn cancelled() -> Trouble {
    Trouble::Other("iptal".into())
}

impl Yt {
    /// Yeni bir ziyaretçi kimliği
    fn visitor_id(&self) -> Res<String> {
        let (hl, gl) = super::place_and_tongue();
        let body = json!({"context": {"client": {
            "clientName": "WEB_REMIX", "clientVersion": super::client_version(), "hl": hl, "gl": gl,
        }}});
        let sent = self
            .agent
            .post(&format!("{ORIGIN}/youtubei/v1/visitor_id"))
            .query("prettyPrint", "false")
            .set("Origin", ORIGIN)
            .set("Cookie", CONSENT)
            .send_json(body);
        let v: Value = sent
            .map_err(|e| super::Failed::from(e).text)?
            .into_json()
            .map_err(|e| e.to_string())?;
        let id = v["responseContext"]["visitorData"]
            .as_str()
            .filter(|s| !s.is_empty());
        id.map(str::to_owned).ok_or_else(|| "visitorData".into())
    }

    /// Parçanın dosyası. `fresh`: eldeki kimlik işe yaramadı
    pub fn open(&self, t: &Track) -> Res<File> {
        self.find(t, false)
    }

    fn find(&self, t: &Track, fresh: bool) -> Res<File> {
        let video = super::video_in(t).ok_or_else(|| t!("Bu şarkı tanınmıyor", "Unknown song").to_owned())?;
        let known = self.visitor.lock().unwrap().clone().filter(|_| !fresh);
        let visitor = match known {
            Some(v) => v,
            None => {
                let v = self.visitor_id()?;
                *self.visitor.lock().unwrap() = Some(v.clone());
                v
            }
        };
        let mut why = String::new();
        for c in &CLIENTS {
            match self.ask(&video, c, &visitor) {
                Ok(f) => return Ok(f),
                // ilk oynatıcının dediği asıl nedendir
                Err(e) if why.is_empty() => why = e,
                Err(_) => {}
            }
        }
        if !fresh {
            return self.find(t, true).map_err(|_| why);
        }
        Err(why)
    }

    fn ask(&self, video: &str, c: &Client, visitor: &str) -> Res<File> {
        let body = json!({
            "context": {"client": {
                "clientName": c.name, "clientVersion": c.version, "deviceMake": "Apple", "deviceModel": c.model,
                "osName": c.os.0, "osVersion": c.os.1, "userAgent": c.agent,
                "hl": if crate::i18n::en() { "en" } else { "tr" }, "visitorData": visitor,
            }},
            "videoId": video, "contentCheckOk": true, "racyCheckOk": true,
        });
        let sent = self
            .agent
            .post("https://www.youtube.com/youtubei/v1/player")
            .query("prettyPrint", "false")
            .set("User-Agent", c.agent)
            .set("Origin", "https://www.youtube.com")
            .set("X-YouTube-Client-Name", c.id)
            .set("X-YouTube-Client-Version", c.version)
            .set("X-Goog-Visitor-Id", visitor)
            .send_json(body);
        let v: Value = sent
            .map_err(|e| super::Failed::from(e).text)?
            .into_json()
            .map_err(|e| e.to_string())?;
        read_player(&v, video, c.agent)
    }

    /// Bütün dosya
    pub fn download(&self, t: &Track, progress: &AtomicU32, cancel: &AtomicBool) -> Res<Vec<u8>> {
        let mut file = self.find(t, false)?;
        // inen parçalar yeni adresle sürdürülür: aynı dosyadır
        let mut got = Slots::new(file.size);
        for turn in 0..TRIES {
            match self.fill(&file, &mut got, progress, cancel) {
                Ok(()) => return Ok(got.whole()),
                Err(Trouble::Other(e)) => return Err(e),
                Err(Trouble::Refused(_)) => {}
            }
            if turn + 1 < TRIES {
                let Ok(next) = self.find(t, true) else { break };
                if next.size != file.size {
                    got = Slots::new(next.size);
                }
                file = next;
            }
        }
        self.from_hls(&file, progress, cancel)
    }

    fn fill(
        &self,
        f: &File,
        got: &mut Slots,
        progress: &AtomicU32,
        cancel: &AtomicBool,
    ) -> Result<(), Trouble> {
        let total = got.parts.len();
        let empty = |p: &Mutex<Option<Vec<u8>>>| p.lock().unwrap().is_none();
        let left: Vec<usize> = (0..total).filter(|&i| empty(&got.parts[i])).collect();
        let done = AtomicUsize::new(total - left.len());
        let next = AtomicUsize::new(0);
        let trouble: Mutex<Option<Trouble>> = Mutex::new(None);
        let (parts, size) = (&got.parts, got.size);
        std::thread::scope(|s| {
            for _ in 0..WORKERS.min(left.len()) {
                s.spawn(|| loop {
                    if cancel.load(Relaxed) || trouble.lock().unwrap().is_some() {
                        return;
                    }
                    let Some(&i) = left.get(next.fetch_add(1, Relaxed)) else {
                        return;
                    };
                    let a = i as u64 * PART;
                    let b = (a + PART).min(size) - 1;
                    let one = self.range(f, a, b).or_else(|e| match e {
                        Trouble::Other(_) => self.range(f, a, b),
                        refused => Err(refused),
                    });
                    match one {
                        Ok(bytes) => {
                            *parts[i].lock().unwrap() = Some(bytes);
                            let d = done.fetch_add(1, Relaxed) + 1;
                            progress.store((d * 1000 / total) as u32, Relaxed);
                        }
                        Err(e) => {
                            trouble.lock().unwrap().get_or_insert(e);
                            return;
                        }
                    }
                });
            }
        });
        if cancel.load(Relaxed) {
            return Err(cancelled());
        }
        trouble.into_inner().unwrap().map_or(Ok(()), Err)
    }

    /// Dosyanın `a`..=`b` baytları
    fn range(&self, f: &File, a: u64, b: u64) -> Result<Vec<u8>, Trouble> {
        let req = self
            .agent
            .get(&format!("{}&range={a}-{b}", f.url))
            .set("User-Agent", f.agent);
        let resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(c, _)) if matches!(c, 401 | 403 | 404 | 410 | 429) => {
                return Err(Trouble::Refused(format!("YouTube: HTTP {c}")))
            }
            Err(e) => return Err(Trouble::Other(super::Failed::from(e).text)),
        };
        let want = b - a + 1;
        let mut out = Vec::with_capacity(want as usize);
        let read = resp.into_reader().take(want + 1).read_to_end(&mut out);
        read.map_err(|e| Trouble::Other(e.to_string()))?;
        if out.len() as u64 != want {
            return Err(Trouble::Other(
                t!("indirme yarım kaldı", "the download was incomplete").into(),
            ));
        }
        Ok(out)
    }

    /// Aynı sesin HLS parçaları: dosya verilmeyince
    fn from_hls(&self, f: &File, progress: &AtomicU32, cancel: &AtomicBool) -> Res<Vec<u8>> {
        let no = || t!("YouTube bu sesi vermedi", "YouTube refused this audio").to_owned();
        let master_url = f.hls.as_deref().ok_or_else(no)?;
        let master = self.text(f, master_url)?;
        let list_url = hls_audio(&master).ok_or_else(no)?;
        let list_url = crate::util::join_url(master_url, &list_url);
        let list = crate::util::parse_media_playlist(&self.text(f, &list_url)?)?;
        let urls: Vec<String> = list
            .segments
            .iter()
            .map(|s| crate::util::join_url(&list_url, s))
            .collect();
        let slots: Vec<Mutex<Option<Vec<u8>>>> = urls.iter().map(|_| Mutex::new(None)).collect();
        let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let bad: Mutex<Option<String>> = Mutex::new(None);
        std::thread::scope(|s| {
            for _ in 0..WORKERS.min(urls.len()) {
                s.spawn(|| loop {
                    if cancel.load(Relaxed) || bad.lock().unwrap().is_some() {
                        return;
                    }
                    let i = next.fetch_add(1, Relaxed);
                    let Some(u) = urls.get(i) else { return };
                    match self.bytes(f, u).or_else(|_| self.bytes(f, u)) {
                        Ok(b) => {
                            *slots[i].lock().unwrap() = Some(adts(b));
                            let d = done.fetch_add(1, Relaxed) + 1;
                            progress.store((d * 1000 / urls.len()) as u32, Relaxed);
                        }
                        Err(e) => {
                            bad.lock().unwrap().get_or_insert(e);
                        }
                    }
                });
            }
        });
        if cancel.load(Relaxed) {
            return Err("iptal".into());
        }
        if let Some(e) = bad.into_inner().unwrap() {
            return Err(e);
        }
        let all = slots.into_iter().filter_map(|s| s.into_inner().unwrap());
        Ok(all.flatten().collect())
    }

    fn bytes(&self, f: &File, url: &str) -> Res<Vec<u8>> {
        let sent = self.agent.get(url).set("User-Agent", f.agent).call();
        let mut out = Vec::new();
        let body = sent.map_err(|e| super::Failed::from(e).text)?.into_reader();
        body.take(SIZE_MAX)
            .read_to_end(&mut out)
            .map_err(|e| e.to_string())?;
        Ok(out)
    }

    fn text(&self, f: &File, url: &str) -> Res<String> {
        Ok(String::from_utf8_lossy(&self.bytes(f, url)?).into_owned())
    }

    /// `from`. saniyeden `len` saniyelik bölüm → (ses, bölümün başladığı saniye)
    pub fn piece(&self, f: &File, from: f64, len: f64, cancel: &AtomicBool) -> Res<(Vec<u8>, f64)> {
        let Some((init, index)) = f.head.filter(|(_, e)| *e < PART) else {
            return Ok((self.rescue(f, cancel)?, 0.0));
        };
        let head = match self.range(f, 0, index) {
            Ok(h) => h,
            Err(Trouble::Refused(_)) => return Ok((self.rescue(f, cancel)?, 0.0)),
            Err(e) => return Err(e.text()),
        };
        let pieces = sidx(&head);
        let want: Vec<&Piece> = pieces
            .iter()
            .filter(|p| p.from + p.secs > from && p.from < from + len)
            .collect();
        let (Some(a), Some(b)) = (want.first(), want.last()) else {
            return Ok((self.rescue(f, cancel)?, 0.0));
        };
        if cancel.load(Relaxed) {
            return Err("iptal".into());
        }
        match self.range(f, a.at, b.at + b.len - 1) {
            Ok(body) => {
                let mut out = head[..=(init as usize).min(head.len() - 1)].to_vec();
                out.extend(body);
                Ok((out, a.from))
            }
            Err(Trouble::Refused(_)) => Ok((self.rescue(f, cancel)?, 0.0)),
            Err(e) => Err(e.text()),
        }
    }

    /// Bölümü ayrı alınamayan dosyanın tamamı
    fn rescue(&self, f: &File, cancel: &AtomicBool) -> Res<Vec<u8>> {
        let id = super::learn(&f.video).unwrap_or_default();
        let t = Track {
            id,
            ..Track::default()
        };
        self.download(&t, &AtomicU32::new(0), cancel)
    }
}

/// İnen parçalar
struct Slots {
    size: u64,
    parts: Vec<Mutex<Option<Vec<u8>>>>,
}

impl Slots {
    fn new(size: u64) -> Self {
        let n = size.div_ceil(PART) as usize;
        Self {
            size,
            parts: (0..n).map(|_| Mutex::new(None)).collect(),
        }
    }

    fn whole(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.size as usize);
        for p in self.parts {
            out.extend(p.into_inner().unwrap().unwrap_or_default());
        }
        out
    }
}

/// Oynatıcının yanıtından ses dosyası
fn read_player(v: &Value, video: &str, agent: &'static str) -> Res<File> {
    let status = &v["playabilityStatus"];
    if status["status"] != "OK" {
        let why = status["reason"].as_str().unwrap_or("?");
        return Err(tf!(
            "YouTube bunu çalmıyor: {}",
            "YouTube won't play this: {}",
            why
        ));
    }
    let data = &v["streamingData"];
    let formats = data["adaptiveFormats"].as_array().map_or(&[][..], Vec::as_slice);
    let num = |x: &Value| x.as_str().and_then(|s| s.parse::<u64>().ok()).or(x.as_u64());
    // 140: AAC-LC 128k. 139 yedek: yarım örnekleme hızında
    let of = |itag: u64| {
        let same = || {
            formats
                .iter()
                .filter(move |f| f["itag"] == itag && f["url"].is_string())
        };
        // dublajlı videoda her dil ayrı gelir
        same()
            .find(|f| f["audioTrack"]["audioIsDefault"] == true)
            .or_else(|| same().next())
    };
    let Some(f) = of(140).or_else(|| of(139)) else {
        if v["videoDetails"]["isLive"] == true {
            return Err(t!("Canlı yayınlar çalınamıyor", "Live streams can't be played").into());
        }
        return Err(t!(
            "Bu videonun çalınabilir bir sesi yok",
            "This video has no playable audio"
        )
        .into());
    };
    let size = num(&f["contentLength"]).filter(|s| (1..=SIZE_MAX).contains(s));
    let head = num(&f["initRange"]["end"]).zip(num(&f["indexRange"]["end"]));
    Ok(File {
        video: video.to_owned(),
        url: f["url"].as_str().unwrap_or_default().to_owned(),
        agent,
        size: size.ok_or_else(|| t!("ses dosyası çok büyük", "the audio file is too big").to_owned())?,
        head: head.filter(|(i, e)| i < e),
        hls: data["hlsManifestUrl"].as_str().map(str::to_owned),
    })
}

/// HLS listesindeki AAC-LC ses (YouTube'da 234)
fn hls_audio(master: &str) -> Option<String> {
    let line = master
        .lines()
        .find(|l| l.starts_with("#EXT-X-MEDIA:") && l.contains("GROUP-ID=\"234\"") && l.contains("URI=\""))?;
    let uri = line.split("URI=\"").nth(1)?;
    Some(uri.split('"').next()?.to_owned())
}

/// Parçanın başındaki zaman etiketini (ID3) at: geriye düz AAC kalır
fn adts(b: Vec<u8>) -> Vec<u8> {
    if b.len() < 10 || !b.starts_with(b"ID3") {
        return b;
    }
    let size = b[6..10].iter().fold(0usize, |n, x| n << 7 | (*x & 0x7f) as usize) + 10;
    b.get(size..).map(<[u8]>::to_vec).unwrap_or(b)
}

/// fMP4'ün bölüm dizini: her bölümün baytları ve süresi
fn sidx(data: &[u8]) -> Vec<Piece> {
    let be = |at: usize, n: usize| {
        let b = data.get(at..at + n)?;
        Some(b.iter().fold(0u64, |v, x| v << 8 | *x as u64))
    };
    let mut at = 0;
    let found = loop {
        let (Some(len), Some(name)) = (be(at, 4), data.get(at + 4..at + 8)) else {
            return Vec::new();
        };
        if name == b"sidx" {
            break (at, len as usize);
        }
        if len < 8 {
            return Vec::new();
        }
        at += len as usize;
    };
    let (start, len) = found;
    let read = || -> Option<Vec<Piece>> {
        let wide = be(start + 8, 1)? == 1;
        let scale = be(start + 16, 4)?.max(1) as f64;
        let w = if wide { 8 } else { 4 };
        let skip = be(start + 20 + w, w)?;
        let mut p = start + 20 + 2 * w + 2;
        let n = be(p, 2)?;
        p += 2;
        let mut at = (start + len) as u64 + skip;
        let mut from = 0.0;
        let mut out = Vec::new();
        for _ in 0..n {
            let (size, secs) = (be(p, 4)? & 0x7fff_ffff, be(p + 4, 4)? as f64 / scale);
            out.push(Piece {
                at,
                len: size,
                from,
                secs,
            });
            at += size;
            from += secs;
            p += 12;
        }
        Some(out)
    };
    read().unwrap_or_default()
}

/// İnmiş dosyanın süresi, ms: çözücü parçalı MP4'ünkini bilemez
pub fn length_of(data: &[u8]) -> Option<u64> {
    let last = *sidx(data).last()?;
    Some(((last.from + last.secs) * 1000.0) as u64).filter(|ms| *ms > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(pieces: &[(u32, u32)]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend([0, 0, 0, 12]);
        b.extend(b"ftypxxxx");
        let len = 32 + 12 * pieces.len() as u32;
        b.extend(len.to_be_bytes());
        b.extend(b"sidx");
        b.extend([0; 4]); // sürüm 0
        b.extend(1u32.to_be_bytes());
        b.extend(1000u32.to_be_bytes());
        b.extend([0; 8]);
        b.extend([0; 2]);
        b.extend((pieces.len() as u16).to_be_bytes());
        for (size, ms) in pieces {
            b.extend(size.to_be_bytes());
            b.extend(ms.to_be_bytes());
            b.extend([0x90, 0, 0, 0]);
        }
        b
    }

    #[test]
    fn index_gives_bytes_and_seconds() {
        let b = index(&[(100, 5000), (80, 2500)]);
        let end = b.len() as u64;
        let p = sidx(&b);
        assert_eq!(
            p[0],
            Piece {
                at: end,
                len: 100,
                from: 0.0,
                secs: 5.0
            }
        );
        assert_eq!(
            p[1],
            Piece {
                at: end + 100,
                len: 80,
                from: 5.0,
                secs: 2.5
            }
        );
        assert_eq!(length_of(&b), Some(7500));
        // yarım ya da bozuk dosya: süre yok, çökme yok
        for n in 0..b.len() {
            let _ = sidx(&b[..n]);
        }
        assert_eq!(length_of(b"\0\0\0\0sid"), None);
        assert_eq!(length_of(&[0; 64]), None);
    }

    #[test]
    fn player_answers() {
        let v = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"hlsManifestUrl": "https://m/x", "adaptiveFormats": [
            {"itag": 251, "url": "https://g/opus", "contentLength": "9"},
            {"itag": 140, "url": "https://g/dub", "contentLength": "5", "audioTrack": {"audioIsDefault": false}},
            {"itag": 140, "url": "https://g/own", "contentLength": "3000000", "audioTrack": {"audioIsDefault": true},
             "initRange": {"start": "0", "end": "722"}, "indexRange": {"start": "723", "end": "1000"}},
        ]}});
        let f = read_player(&v, "dQw4w9WgXcQ", "x").unwrap();
        assert_eq!(
            (f.url.as_str(), f.size, f.head),
            ("https://g/own", 3_000_000, Some((722, 1000)))
        );
        let v = json!({"playabilityStatus": {"status": "LOGIN_REQUIRED", "reason": "Yaş sınırı"}});
        assert!(read_player(&v, "a", "x").err().unwrap().contains("Yaş sınırı"));
        // yalnızca şifreli imzalı adresler: çalınmaz
        let v = json!({"playabilityStatus": {"status": "OK"}, "streamingData": {"adaptiveFormats": [
            {"itag": 140, "signatureCipher": "s=1"}]}});
        assert!(read_player(&v, "a", "x").is_err());
    }

    #[test]
    fn hls_parts_lose_their_tag() {
        let master = "#EXTM3U\n#EXT-X-MEDIA:URI=\"https://m/233\",TYPE=AUDIO,GROUP-ID=\"233\"\n\
                      #EXT-X-MEDIA:URI=\"https://m/234\",TYPE=AUDIO,GROUP-ID=\"234\"";
        assert_eq!(hls_audio(master).as_deref(), Some("https://m/234"));
        let mut b = b"ID3\x04\0\0\0\0\0\x03abc".to_vec();
        b.extend([0xff, 0xf1]);
        assert_eq!(adts(b), [0xff, 0xf1]);
        assert_eq!(adts(vec![0xff, 0xf1, 1]), [0xff, 0xf1, 1]);
    }
}
