//! Rust, audio.rs, symphonia → rodio Source köprüsü; fMP4 (fragmented) AAC + MP3, sarma = yeniden aç + paket atla.
//!
//! Çözme ve efektler (tempo, yankı, 8D) ayrı, yüksek öncelikli bir thread'de ~0.8 sn önden yapılır;
//! ses kartının geri çağırması yalnızca hazır örnekleri kopyalar. Böylece işlemci başka işle meşgulken
//! takılma/cızırtı olmaz, uzun mix'lerde sarma da ses thread'ini bekletmez.
//!
//! rodio 0.20'nin kendi Decoder'ı fragmented MP4'te init sırasında seek'e çalışıp
//! `unreachable!` ile panic atıyor (decoder/symphonia.rs:45), o yüzden kullanılmıyor.

use crate::dsp::{soft_limit, Blend, Lane, Pan8d, Resampler, Reverb, Stretch, VocalCut};
use rodio::source::SeekError;
use rodio::Source;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::codecs::{Decoder as SymDecoder, DecoderOptions, CODEC_TYPE_MP3, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTagKey, StandardVisualKey, Visual};
use symphonia::core::probe::Hint;
use symphonia::core::units::TimeBase;

/// Çözücü kütüphanesi bozuk dosyada çökebilir: thread düşmesin, dosya "açılamadı" sayılsın
fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err("ses verisi bozuk".into()))
}

struct Opened {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn SymDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    n_frames: Option<u64>,
    rate: Option<u32>,
    channels: Option<u16>,
}

fn open(data: &Arc<[u8]>) -> Result<Opened, String> {
    let mss = MediaSourceStream::new(
        Box::new(Cursor::new(data.clone())),
        MediaSourceStreamOptions::default(),
    );
    let probed = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("format tanınmadı: {e}"))?;
    let format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("ses izi bulunamadı")?;
    let params = track.codec_params.clone();
    let track_id = track.id;
    let decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|e| format!("codec desteklenmiyor: {e}"))?;
    Ok(Opened {
        format,
        decoder,
        track_id,
        time_base: params.time_base,
        n_frames: params.n_frames,
        rate: params.sample_rate,
        channels: params.channels.map(|c| c.count() as u16),
    })
}

struct Dec {
    data: Arc<[u8]>,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn SymDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    total: Option<Duration>,
    channels: u16,
    rate: u32,
    scratch: Option<SampleBuffer<f32>>,
    buf: Vec<f32>,
    pos: usize,
}

impl Dec {
    fn new(data: Arc<[u8]>) -> Result<Self, String> {
        let o = guarded(|| open(&data))?;
        let rate = o.rate.unwrap_or(44_100);
        let total = match (o.n_frames, o.time_base) {
            (Some(n), Some(tb)) => {
                let t = tb.calc_time(n);
                Some(Duration::from_secs_f64(t.seconds as f64 + t.frac))
            }
            (Some(n), None) if rate > 0 => Some(Duration::from_secs_f64(n as f64 / rate as f64)),
            _ => None,
        };
        let mut src = Self {
            data,
            format: o.format,
            decoder: o.decoder,
            track_id: o.track_id,
            time_base: o.time_base,
            total,
            channels: o.channels.unwrap_or(2),
            rate,
            scratch: None,
            buf: Vec::new(),
            pos: 0,
        };
        // İlk paketi çöz: AAC'de kanal sayısı çoğu zaman ancak burada kesinleşir
        if !src.refill() {
            return Err("ses verisi çözülemedi (ilk paket)".into());
        }
        Ok(src)
    }

    fn packet_secs(&self, ts: u64) -> f64 {
        match self.time_base {
            Some(tb) => {
                let t = tb.calc_time(ts);
                t.seconds as f64 + t.frac
            }
            None => ts as f64 / self.rate.max(1) as f64,
        }
    }

    /// Sonraki paketi çözüp tampona koyar; akış bittiyse false.
    fn refill(&mut self) -> bool {
        guarded(|| Ok(self.next_part())).unwrap_or(false)
    }

    fn next_part(&mut self) -> bool {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return false, // EOF ya da okunamayan veri → parça biter
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let (ch, rate) = copy_out(&mut self.scratch, &mut self.buf, decoded);
                    // Kaynak parametreleri parça boyunca sabit kabul edilir
                    self.channels = ch;
                    self.rate = rate;
                    self.pos = 0;
                    if !self.buf.is_empty() {
                        return true;
                    }
                }
                Err(SymError::DecodeError(_)) => continue, // bozuk tek paket: atla
                Err(_) => return false,
            }
        }
    }

    /// Yeniden aç, hedefe kadar paketleri çözmeden atla, hedef paketin içinde hizala.
    /// `newer`: bu arada başka bir sarma istendiyse yarıda bırak (uzun kayıtta teker/sürükleme takılmasın)
    fn seek_to(&mut self, target: Duration, newer: impl Fn() -> bool) -> Result<(), String> {
        guarded(|| self.skip_to(target, newer))
    }

    fn skip_to(&mut self, target: Duration, newer: impl Fn() -> bool) -> Result<(), String> {
        let o = open(&self.data)?;
        self.format = o.format;
        self.decoder = o.decoder;
        self.track_id = o.track_id;
        self.time_base = o.time_base;
        self.buf.clear();
        self.pos = 0;
        let target_s = target.as_secs_f64();
        let mut skipped = 0u32;
        loop {
            skipped += 1;
            if skipped % 512 == 0 && newer() {
                return Ok(());
            }
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return Ok(()), // hedef sondan sonra → parça biter
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            let start = self.packet_secs(packet.ts());
            let end = self.packet_secs(packet.ts() + packet.dur());
            if end <= target_s {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let (ch, rate) = copy_out(&mut self.scratch, &mut self.buf, decoded);
                    self.channels = ch;
                    self.rate = rate;
                    if !self.buf.is_empty() {
                        let skip_frames = ((target_s - start).max(0.0) * self.rate as f64) as usize;
                        self.pos = (skip_frames * self.channels as usize).min(self.buf.len());
                        // pos kanal sınırına hizalı kalır (skip_frames * channels)
                        return Ok(());
                    }
                }
                Err(SymError::DecodeError(_)) => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

/// İkiden çok kanalı ikiye indir: orta ve arka kanallar iki yana dağılır, derin bas (LFE) katılmaz
fn to_stereo(buf: &mut Vec<f32>, ch: usize) {
    let frames = buf.len() / ch;
    for i in 0..frames {
        let f = &buf[i * ch..(i + 1) * ch];
        // sıra: ön sol, ön sağ, orta, (LFE), arka/yan çiftler
        let mid = f[2] * 0.707;
        let rest = if ch >= 6 { 4 } else { 3 };
        let (mut l, mut r) = (f[0] + mid, f[1] + mid);
        for (k, v) in f.iter().enumerate().skip(rest) {
            match (k - rest) % 2 {
                0 => l += v * 0.707,
                _ => r += v * 0.707,
            }
        }
        (buf[i * 2], buf[i * 2 + 1]) = (l * 0.5, r * 0.5);
    }
    buf.truncate(frames * 2);
}

/// Çözülmüş paketi interleaved f32 olarak `buf`'a yazar → (kanal, Hz).
fn copy_out(
    scratch: &mut Option<SampleBuffer<f32>>,
    buf: &mut Vec<f32>,
    decoded: AudioBufferRef<'_>,
) -> (u16, u32) {
    let spec = *decoded.spec();
    let needed = decoded.capacity() * spec.channels.count();
    if scratch.as_ref().map_or(true, |sb| sb.capacity() < needed) {
        *scratch = Some(SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
    }
    let sb = scratch.as_mut().expect("az önce oluşturuldu");
    sb.copy_interleaved_ref(decoded);
    buf.clear();
    buf.extend_from_slice(sb.samples());
    let ch = spec.channels.count().max(1);
    if ch > 2 {
        to_stereo(buf, ch);
    }
    (ch.min(2) as u16, spec.rate)
}

/// Eski mp3'lerde Türkçe harfler Latin-1 sayılarak yazılmıştır: "Þarký" → "Şarkı".
/// Bu harflerin gerçekten kullanıldığı dillere (İzlandaca, Çekçe) dokunulmaz.
fn latin5(v: &str) -> String {
    let foreign = |c: char| "áéíóúàèìòùæåäãõñøßëïêôÁÉÍÓÚÆÅÄØ".contains(c) || c > 'ÿ';
    if v.chars().any(foreign) {
        return v.to_owned();
    }
    v.chars()
        .map(|c| match c {
            'Þ' => 'Ş',
            'þ' => 'ş',
            'Ð' => 'Ğ',
            'ð' => 'ğ',
            'Ý' => 'İ',
            'ý' => 'ı',
            c => c,
        })
        .collect()
}

fn tidy(v: &str) -> String {
    let v = v.trim_matches(['\0', ' ', '\n', '\r']);
    if crate::i18n::en() {
        v.to_owned()
    } else {
        latin5(v)
    }
}

/// mp3'ün sonundaki en eski etiket biçimi (ID3v1): parça, sanatçı, albüm
fn id3v1(path: &std::path::Path) -> Option<[String; 3]> {
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(SeekFrom::End(-128)).ok()?;
    let mut b = [0u8; 128];
    f.read_exact(&mut b).ok()?;
    let text = |b: &[u8]| {
        let b = b.split(|c| *c == 0).next().unwrap_or_default();
        match std::str::from_utf8(b) {
            Ok(s) => tidy(s),
            Err(_) => tidy(&b.iter().map(|c| *c as char).collect::<String>()),
        }
    };
    b.starts_with(b"TAG")
        .then(|| [text(&b[3..33]), text(&b[33..63]), text(&b[63..93])])
}

/// Dosyanın etiketleri ve biçimi
#[derive(Default, Debug)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub lyrics: String,
    pub disc: u32,
    pub no: u32,
    /// kapağın dosyası (jpeg/png)
    pub cover: Option<Vec<u8>>,
    pub ms: u64,
    /// "FLAC 44,1 kHz"
    pub badge: String,
}

impl Tags {
    fn take(&mut self, r: &MetadataRevision) {
        // "3/12" biçiminde yazılmış olabilir
        let number = |v: &str| {
            let d: String = v.trim().chars().take_while(char::is_ascii_digit).collect();
            d.parse().unwrap_or(0)
        };
        for t in r.tags() {
            let v = tidy(&t.value.to_string());
            let slot = match t.std_key {
                Some(StandardTagKey::TrackTitle) => &mut self.title,
                Some(StandardTagKey::Artist) => &mut self.artist,
                Some(StandardTagKey::Album) => &mut self.album,
                Some(StandardTagKey::AlbumArtist) => &mut self.album_artist,
                Some(StandardTagKey::Genre) => &mut self.genre,
                Some(StandardTagKey::Lyrics) => &mut self.lyrics,
                Some(StandardTagKey::TrackNumber) => {
                    self.no = number(&v);
                    continue;
                }
                Some(StandardTagKey::DiscNumber) => {
                    self.disc = number(&v);
                    continue;
                }
                _ => continue,
            };
            if slot.is_empty() {
                *slot = v;
            }
        }
        let front = |v: &&Visual| v.usage == Some(StandardVisualKey::FrontCover);
        let all = r.visuals();
        if let Some(v) = all.iter().find(front).or_else(|| all.first()) {
            self.cover = self.cover.take().or_else(|| Some(v.data.to_vec()));
        }
    }
}

/// Diskteki ses dosyasının etiketleri, kapağı ve süresi; çalınamayacaksa hata
pub fn read_tags(path: &std::path::Path) -> Result<Tags, String> {
    guarded(|| tags_of(path))
}

fn tags_of(path: &std::path::Path) -> Result<Tags, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut hint = Hint::new();
    hint.with_extension(&ext);
    let mut found = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("format tanınmadı: {e}"))?;
    let mut t = Tags::default();
    // mp3'te etiket sesten önce, ötekilerde kabın içinde gelir
    if let Some(r) = found.format.metadata().skip_to_latest() {
        t.take(r);
    }
    if let Some(mut m) = found.metadata.get() {
        if let Some(r) = m.skip_to_latest() {
            t.take(r);
        }
    }
    if ext == "mp3" && t.title.is_empty() && t.artist.is_empty() {
        if let Some(v) = id3v1(path) {
            [t.title, t.artist, t.album] = v;
        }
    }
    let track = found
        .format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("ses izi bulunamadı")?;
    let (id, p) = (track.id, track.codec_params.clone());
    let rate = p.sample_rate.unwrap_or(44_100).max(1);
    let secs = |n: u64| match p.time_base {
        Some(tb) => {
            let t = tb.calc_time(n);
            t.seconds as f64 + t.frac
        }
        None => n as f64 / rate as f64,
    };
    // süresi yazılmamış ya da kütüphanenin baştaki birkaç paketten kestirdiği dosyada bütün paketler sayılır
    let guess = ext == "aac" || (p.codec == CODEC_TYPE_MP3 && p.delay.is_none());
    let known = p.n_frames.filter(|n| *n > 0 && !guess);
    // çözemediğimiz türler ve ses sanılan başka dosyalar burada elenir
    let mut dec = symphonia::default::get_codecs()
        .make(&p, &DecoderOptions::default())
        .map_err(|e| format!("codec desteklenmiyor: {e}"))?;
    let (mut good, mut tries, mut end) = (false, 0, 0);
    while let Ok(k) = found.format.next_packet() {
        if k.track_id() != id {
            continue;
        }
        end = k.ts() + k.dur();
        if !good {
            good = dec.decode(&k).is_ok();
            tries += 1;
        }
        if (good && known.is_some()) || (!good && tries == 16) {
            break;
        }
    }
    if !good {
        return Err("ses çözülemedi".into());
    }
    t.ms = (secs(known.unwrap_or(end)) * 1000.0) as u64;
    let name = match ext.as_str() {
        "m4a" | "m4b" | "mp4" | "aac" => "AAC".to_owned(),
        "oga" => "OGG".to_owned(),
        "aif" => "AIFF".to_owned(),
        e => e.to_uppercase(),
    };
    let khz = format!("{:.1}", rate as f64 / 1000.0).replace(".0", "");
    t.badge = format!("{name} {khz} kHz");
    Ok(t)
}

/// Dalga formu için bütün parçanın tepeleri, `n` eşit dilimde
pub fn peaks(data: &Arc<[u8]>, n: usize) -> Option<Vec<f32>> {
    const STEP: usize = 1024;
    let mut dec = Dec::new(data.clone()).ok()?;
    let mut out: Vec<f32> = Vec::new();
    let (mut top, mut count) = (0.0f32, 0usize);
    loop {
        for v in &dec.buf {
            top = top.max(v.abs());
            count += 1;
            if count == STEP {
                out.push(top);
                (top, count) = (0.0, 0);
            }
        }
        if !dec.refill() {
            break;
        }
    }
    if out.is_empty() {
        return None;
    }
    // tepeler yerine dilimin ortalaması: dalga formu duvar gibi görünmesin
    let n = n.min(out.len());
    let avg = |k: usize| {
        let (a, b) = (
            k * out.len() / n,
            ((k + 1) * out.len() / n).max(k * out.len() / n + 1),
        );
        out[a..b].iter().sum::<f32>() / (b - a) as f32
    };
    Some((0..n).map(avg).collect())
}

// ---------------------------------------------------------------- efekt ayarları

/// Çözücü thread'inin her pakette okuduğu efekt ayarları (kilitsiz)
pub struct Fx {
    tempo: AtomicU32,
    /// yarım ton cinsinden ton kaydırma
    pitch: AtomicU32,
    vocal: AtomicU32,
    reverb: AtomicU32,
    room: AtomicU32,
    pan8d: AtomicU32,
    normalize: Arc<AtomicBool>,
}

impl Fx {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            tempo: AtomicU32::new(1.0f32.to_bits()),
            pitch: AtomicU32::new(0),
            vocal: AtomicU32::new(0),
            normalize: Arc::default(),
            reverb: AtomicU32::new(0),
            room: AtomicU32::new(0.6f32.to_bits()),
            pan8d: AtomicU32::new(0),
        })
    }
    /// Efektleri ayrı, "seviye eşitleme" ayarı ortak (şarkıya özel ses)
    pub fn sibling(&self) -> Arc<Self> {
        let mut fx = Self::new();
        if let Some(f) = Arc::get_mut(&mut fx) {
            f.normalize = self.normalize.clone();
        }
        fx
    }
    fn get(a: &AtomicU32) -> f32 {
        f32::from_bits(a.load(Relaxed))
    }
    /// Tonu koruyarak tempo (1 = kapalı)
    pub fn set_tempo(&self, v: f32) {
        self.tempo.store(v.clamp(0.5, 2.0).to_bits(), Relaxed);
    }
    /// Tempoyu bozmadan ton, yarım ton (0 = kapalı, ±12)
    pub fn set_pitch(&self, semitones: f32) {
        self.pitch.store(semitones.clamp(-12.0, 12.0).to_bits(), Relaxed);
    }
    /// Plak gibi hız: tempoyla birlikte ton da değişir, üstüne `semitones`. Ses kartı önündeki hız katmanına
    /// dokunmadığı için her parça kendi hızında çalabilir.
    pub fn set_record(&self, speed: f32, semitones: f32) {
        self.set_tempo(speed);
        let bend = 12.0 * speed.clamp(0.5, 2.0).log2();
        self.pitch
            .store((semitones + bend).clamp(-24.0, 24.0).to_bits(), Relaxed);
    }
    /// Vokal kısma, 0..1 (0 = kapalı)
    pub fn set_vocal(&self, amount: f32) {
        self.vocal.store(amount.clamp(0.0, 1.0).to_bits(), Relaxed);
    }
    /// Parça kazançları uygulansın mı (ses seviyesi eşitleme)
    pub fn set_normalize(&self, on: bool) {
        self.normalize.store(on, Relaxed);
    }
    /// Yankı miktarı ve oda boyutu, 0..1 (miktar 0 = kapalı)
    pub fn set_reverb(&self, mix: f32, room: f32) {
        self.reverb.store(mix.clamp(0.0, 1.0).to_bits(), Relaxed);
        self.room.store(room.clamp(0.0, 1.0).to_bits(), Relaxed);
    }
    /// 8D dönme hızı, tur/sn (0 = kapalı)
    pub fn set_pan8d(&self, hz: f32) {
        self.pan8d.store(hz.clamp(0.0, 2.0).to_bits(), Relaxed);
    }
}

// ---------------------------------------------------------------- önden çözen kaynak

/// Çözücü thread'inden gelen parça
struct Chunk {
    epoch: u64,
    /// ilk örneğin parçadaki konumu (kare)
    media_start: u64,
    /// çıkış karesi başına kaç ortam karesi (tempo)
    ratio: f32,
    data: Vec<f32>,
    /// parça bitti (veri taşımaz)
    end: bool,
}

/// Önden çözme tamponu: paket ~23 ms → 64 paket ≈ 1,5 sn
const AHEAD_CHUNKS: usize = 64;

/// Otomatik DJ: yeni parça önce eskisinin temposunda çalar, sonra kendi temposuna döner (ton hep aynı)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub tempo: f64,
    /// bu saniyeye kadar sabit
    pub until: f64,
    /// kendi temposuna dönme süresi
    pub len: f64,
}

impl Glide {
    fn at(&self, t: f64) -> f64 {
        let x = ((t - self.until) / self.len.max(0.01)).clamp(0.0, 1.0);
        self.tempo + (1.0 - self.tempo) * x * x * (3.0 - 2.0 * x)
    }
}

/// Parçayı ortasından ve otomatik DJ geçişiyle başlatmak için
#[derive(Clone, Copy, Debug)]
pub struct Deck {
    /// başlanacak yer (sn)
    pub at: f64,
    pub glide: Glide,
    pub lane: Lane,
}

struct Ctl {
    seek: Mutex<Option<(u64, Duration)>>,
    /// her sarmada artar; çıkış bu nesilden eski verileri atar
    epoch: AtomicU64,
    /// bu parçanın seviye eşitleme kazancı (f32 bitleri)
    gain: AtomicU32,
    /// kaynak bırakıldı
    closed: AtomicBool,
    /// otomatik DJ geçişindeki pay ve geçici tempo
    lane: Mutex<Option<Lane>>,
    glide: Mutex<Option<Glide>>,
}

impl Ctl {
    fn wants_seek(&self) -> bool {
        self.seek.lock().unwrap().is_some()
    }
}

pub struct SymSource {
    rx: Receiver<Chunk>,
    ctl: Arc<Ctl>,
    chunk: Option<Chunk>,
    idx: usize,
    channels: u16,
    rate: u32,
    total: Option<Duration>,
    /// ortam konumu (interleaved örnek); hız/tempodan bağımsız gerçek konum
    counter: Arc<AtomicU64>,
    since_store: u32,
    /// probe için: veri yoksa sessizlik yerine bekle
    blocking: bool,
    boosted: bool,
    ended: bool,
}

impl Drop for SymSource {
    fn drop(&mut self) {
        self.ctl.closed.store(true, Relaxed);
    }
}

/// SymSource'un konumunu dışarıdan okumak için (ses thread'i hız değişse de doğru konumu verir)
#[derive(Clone)]
pub struct PosHandle {
    counter: Arc<AtomicU64>,
    ctl: Arc<Ctl>,
    pub rate: u32,
    pub channels: u16,
}

impl PosHandle {
    /// Doğrudan çözücüye sar: rodio'nun hız katmanını atlar (hız ≠ 1'de konumun kaymaması için),
    /// ses thread'ini de bekletmez
    pub fn seek(&self, pos: Duration) {
        // elle sarıldı: bu parçanın açılış geçişi biter (kapanış geçişi yerinde kalır)
        *self.ctl.glide.lock().unwrap() = None;
        let lane = *self.ctl.lane.lock().unwrap();
        if lane.is_some_and(|l| l.incoming) {
            self.set_lane(None);
        }
        let ep = self.ctl.epoch.fetch_add(1, Relaxed) + 1;
        *self.ctl.seek.lock().unwrap() = Some((ep, pos));
        let ch = self.channels.max(1) as u64;
        self.counter
            .store((pos.as_secs_f64() * self.rate as f64) as u64 * ch, Relaxed);
    }

    /// Bu parçanın sonundaki otomatik DJ geçişi (None: vazgeçildi)
    pub fn set_lane(&self, lane: Option<Lane>) {
        *self.ctl.lane.lock().unwrap() = lane;
    }

    /// Bu parça `at`e gelince başlasın diye bekletilecek kaynak için işaret
    pub fn cue(&self, at: f64) -> Cue {
        Cue {
            follow: self.counter.clone(),
            at: (at.max(0.0) * self.rate as f64) as u64 * self.channels.max(1) as u64,
            state: Arc::new(AtomicU8::new(CUE_WAITING)),
        }
    }

    pub fn set_gain(&self, g: f32) {
        self.ctl.gain.store(g.to_bits(), Relaxed);
    }

    pub fn get(&self) -> Duration {
        let frames = self.counter.load(Relaxed) / self.channels.max(1) as u64;
        Duration::from_secs_f64(frames as f64 / self.rate.max(1) as f64)
    }
}

impl SymSource {
    /// Ses çalmak için: tampon boşalırsa (çok nadir) kısa sessizlik verir, ses kartını bekletmez
    /// `gain`: seviye eşitleme kazancı (1 = dokunma), `at`: başlanacak yer (sn)
    pub fn new(data: Arc<[u8]>, fx: Arc<Fx>, gain: f32, at: f64) -> Result<Self, String> {
        Self::build(data, fx, gain, false, at, None)
    }

    /// Otomatik DJ: parça `deck.at`ten, geçiş eğrisi ve geçici temposuyla başlar
    pub fn new_deck(data: Arc<[u8]>, fx: Arc<Fx>, gain: f32, deck: Deck) -> Result<Self, String> {
        Self::build(data, fx, gain, false, deck.at, Some(deck))
    }

    /// Test/probe için: veri gelene kadar bekler
    pub fn new_blocking(bytes: Vec<u8>, fx: Arc<Fx>) -> Result<Self, String> {
        Self::build(bytes.into(), fx, 1.0, true, 0.0, None)
    }

    fn build(
        data: Arc<[u8]>,
        fx: Arc<Fx>,
        gain: f32,
        blocking: bool,
        at: f64,
        deck: Option<Deck>,
    ) -> Result<Self, String> {
        let dec = Dec::new(data)?;
        let (channels, rate, total) = (dec.channels, dec.rate, dec.total);
        let start = at.max(0.0);
        let (tx, rx) = sync_channel::<Chunk>(AHEAD_CHUNKS);
        let ctl = Arc::new(Ctl {
            seek: Mutex::new((start > 0.0).then(|| (0, Duration::from_secs_f64(start)))),
            epoch: AtomicU64::new(0),
            gain: AtomicU32::new(gain.to_bits()),
            closed: AtomicBool::new(false),
            lane: Mutex::new(deck.map(|d| d.lane)),
            glide: Mutex::new(deck.map(|d| d.glide)),
        });
        let c2 = ctl.clone();
        std::thread::Builder::new()
            .name("decoder".into())
            .spawn(move || decode_thread(dec, tx, c2, fx))
            .map_err(|e| format!("çözücü thread'i açılamadı: {e}"))?;
        let mut src = Self {
            rx,
            ctl,
            chunk: None,
            idx: 0,
            channels,
            rate,
            total,
            counter: Arc::new(AtomicU64::new(
                (start * rate as f64) as u64 * channels.max(1) as u64,
            )),
            since_store: 0,
            blocking,
            boosted: false,
            ended: false,
        };
        // ilk parçayı burada (ses thread'i dışında) bekle: başlangıçta boşluk olmasın
        match src.rx.recv_timeout(Duration::from_millis(1500)) {
            Ok(c) => src.chunk = Some(c),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("ses verisi çözülemedi (ilk paket)".into()),
        }
        Ok(src)
    }

    pub fn pos_handle(&self) -> PosHandle {
        PosHandle {
            counter: self.counter.clone(),
            ctl: self.ctl.clone(),
            rate: self.rate,
            channels: self.channels,
        }
    }

    pub fn total(&self) -> Option<Duration> {
        self.total
    }

    fn store_pos(&mut self) {
        if let Some(c) = &self.chunk {
            let ch = self.channels.max(1) as u64;
            let out_frames = (self.idx as u64) / ch;
            let media = c.media_start + (out_frames as f32 * c.ratio) as u64;
            self.counter.store(media * ch, Relaxed);
        }
    }
}

/// Windows: çözücü thread'ini öne al ki işlemci meşgulken ses aç kalmasın
pub fn boost_thread() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

/// Windows: ses kartı geri çağırma thread'i en yüksek öncelikte çalışsın
fn boost_audio_callback() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    }
}

fn decode_thread(mut dec: Dec, tx: std::sync::mpsc::SyncSender<Chunk>, ctl: Arc<Ctl>, fx: Arc<Fx>) {
    boost_thread();
    let ch = dec.channels.max(1) as usize;
    let mut stretch = Stretch::new(dec.channels, dec.rate);
    let mut resample = Resampler::new(dec.channels, dec.rate);
    let mut vocal = VocalCut::new(dec.channels, dec.rate);
    let mut stretched: Vec<f32> = Vec::new();
    // seviye kazancı: ilk pakette hedeften başlar, sonradan değişirse yumuşakça kayar
    let mut level: Option<f32> = None;
    let mut reverb = Reverb::new(dec.channels, dec.rate);
    let mut pan = Pan8d::new(dec.channels, dec.rate);
    let mut blend = Blend::new(dec.channels, dec.rate);
    let mut epoch = 0u64;
    let mut media = 0u64;
    // tempo değiştirme sürüyorsa, uzatıcıya verilen ilk karenin parçadaki yeri
    let mut stretching: Option<u64> = None;
    // plak gibi hız: uzatmadan, yalnızca yeniden örnekleyerek
    let mut bending = false;
    // Dec::new ilk paketi zaten çözdü; tamponda bekliyor
    let mut have = !dec.buf.is_empty();
    loop {
        // kilit yalnızca isteği alırken tutulur: uzun bir sarma sürerken yenisi beklemesin
        let wanted = ctl.seek.lock().unwrap().take();
        if let Some((ep, to)) = wanted {
            epoch = ep;
            stretch.reset();
            resample.reset();
            stretching = None;
            bending = false;
            if dec.seek_to(to, || ctl.wants_seek()).is_err() {
                return;
            }
            if ctl.wants_seek() {
                continue;
            }
            // seek_to hedef paketi çözdü; pos hedefe hizalı
            media = (to.as_secs_f64() * dec.rate as f64) as u64;
            have = !dec.buf.is_empty();
        }
        if !have && !dec.refill() {
            // parça bitti. Önden çözülen son ~1,5 sn çalınırken geri sarılabilir: kaynak bırakılana dek bekle
            let last = Chunk {
                epoch,
                media_start: media,
                ratio: 1.0,
                data: Vec::new(),
                end: true,
            };
            if tx.send(last).is_err() {
                return;
            }
            while !ctl.wants_seek() {
                if ctl.closed.load(Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            continue;
        }
        have = false;
        let raw = &dec.buf[dec.pos..];
        let in_frames = (raw.len() / ch) as u64;
        let mut tempo = Fx::get(&fx.tempo);
        let glide = *ctl.glide.lock().unwrap();
        if let Some(g) = glide {
            tempo *= g.at(media as f64 / dec.rate as f64) as f32;
        }
        let pitch = Fx::get(&fx.pitch);
        let mut data = Vec::with_capacity(raw.len());
        // çıkan ilk karenin parçadaki yeri: uzatıcı biraz geriden gelir
        let mut first = media;
        // tonu r kat kaydır: önce r kat uzat, sonra r kat hızlı oku → süre aynı kalır
        let r = 2f64.powf(pitch as f64 / 12.0);
        let ratio = if pitch.abs() > 0.01 && (tempo as f64 / r - 1.0).abs() < 0.0005 {
            stretched.clear();
            if let Some(origin) = stretching.take() {
                first = origin + stretch.finish(&mut stretched);
            } else if !bending {
                resample.reset();
            }
            bending = true;
            stretched.extend_from_slice(raw);
            resample.process(&stretched, r, &mut data);
            tempo
        } else if (tempo - 1.0).abs() > 0.0004 || pitch.abs() > 0.01 {
            bending = false;
            let origin = *stretching.get_or_insert_with(|| {
                stretch.reset();
                resample.reset();
                media
            });
            first = origin + stretch.pos();
            if pitch.abs() > 0.01 {
                stretched.clear();
                stretch.process(raw, (tempo as f64 / r) as f32, &mut stretched);
                resample.process(&stretched, r, &mut data);
            } else {
                stretch.process(raw, tempo, &mut data);
            }
            tempo
        } else {
            bending = false;
            if let Some(origin) = stretching.take() {
                first = origin + stretch.finish(&mut data);
            }
            data.extend_from_slice(raw);
            1.0
        };
        let want = if fx.normalize.load(Relaxed) {
            f32::from_bits(ctl.gain.load(Relaxed))
        } else {
            1.0
        };
        let from = level.unwrap_or(want);
        level = Some(ramp_gain(&mut data, ch, from, want));
        vocal.process(&mut data, Fx::get(&fx.vocal));
        reverb.process(&mut data, Fx::get(&fx.reverb), Fx::get(&fx.room));
        pan.process(&mut data, Fx::get(&fx.pan8d));
        let lane = *ctl.lane.lock().unwrap();
        if let Some(l) = lane {
            let sec = 1.0 / dec.rate as f64;
            blend.process(&mut data, &l, first as f64 * sec, ratio as f64 * sec);
        }
        let chunk = Chunk {
            epoch,
            media_start: first,
            ratio,
            data,
            end: false,
        };
        media += in_frames;
        if tx.send(chunk).is_err() {
            return; // kaynak bırakıldı (parça değişti/durdu)
        }
    }
}

/// Kazancı `from`dan `to`ya en fazla %6'lık adımlarla kaydırarak uygular; yükseltince taşan tepeleri yumuşatır.
/// Parti sonunda ulaşılan kazancı döndürür.
fn ramp_gain(data: &mut [f32], ch: usize, from: f32, to: f32) -> f32 {
    if from == 1.0 && to == 1.0 {
        return 1.0;
    }
    let frames = (data.len() / ch.max(1)).max(1);
    let end = to.clamp(from * 0.94, from * 1.06 + 1e-4);
    let end = if (end - to).abs() < 0.002 { to } else { end };
    for (i, frame) in data.chunks_exact_mut(ch.max(1)).enumerate() {
        let g = from + (end - from) * (i as f32 / frames as f32);
        for x in frame {
            *x = soft_limit(*x * g);
        }
    }
    end
}

/// Ses seviyesini ölçer → (LUFS, tepe). Uzun parçalarda eşit aralıklı 1,2 sn'lik ~60 pencere çözülür,
/// arası çözülmeden atlanır; böylece saatlik mix de bir saniyenin altında biter.
pub fn measure(data: &Arc<[u8]>, dur: Duration) -> Option<(f32, f32)> {
    const WINDOW: f64 = 1.2;
    let mut o = open(data).ok()?;
    let every = (dur.as_secs_f64() / 60.0).max(WINDOW);
    let mut meter: Option<crate::loudness::Meter> = None;
    let (mut scratch, mut buf) = (None, Vec::new());
    let mut skipped = false;
    while let Ok(packet) = o.format.next_packet() {
        if packet.track_id() != o.track_id {
            continue;
        }
        let t = match o.time_base {
            Some(tb) => {
                let t = tb.calc_time(packet.ts());
                t.seconds as f64 + t.frac
            }
            None => packet.ts() as f64 / o.rate.unwrap_or(44_100).max(1) as f64,
        };
        if every > WINDOW && t % every >= WINDOW {
            skipped = true;
            continue;
        }
        let Ok(decoded) = o.decoder.decode(&packet) else {
            continue;
        };
        let (ch, rate) = copy_out(&mut scratch, &mut buf, decoded);
        let m = meter.get_or_insert_with(|| crate::loudness::Meter::new(ch, rate));
        if std::mem::take(&mut skipped) {
            m.gap();
            continue; // atlamadan sonraki ilk paket önceki paketin kalıntısını taşır
        }
        m.push(&buf);
    }
    meter?.finish()
}

/// Parçanın bir bölümünü tek kanala indirip çözer → (örnekler, Hz, ilk örneğin saniyesi)
pub fn decode_part(data: &Arc<[u8]>, from: f64, secs: f64) -> Option<(Vec<f32>, u32, f64)> {
    let mut o = open(data).ok()?;
    let (mut scratch, mut buf) = (None, Vec::new());
    let mut out: Vec<f32> = Vec::new();
    let mut start = None;
    let mut rate = o.rate.unwrap_or(44_100);
    let mut warm = from <= 0.0;
    while let Ok(packet) = o.format.next_packet() {
        if packet.track_id() != o.track_id {
            continue;
        }
        let secs_of = |ts: u64| match o.time_base {
            Some(tb) => {
                let t = tb.calc_time(ts);
                t.seconds as f64 + t.frac
            }
            None => ts as f64 / o.rate.unwrap_or(44_100).max(1) as f64,
        };
        if secs_of(packet.ts() + packet.dur()) <= from {
            continue;
        }
        let Ok(decoded) = o.decoder.decode(&packet) else {
            continue;
        };
        if !std::mem::replace(&mut warm, true) {
            continue; // atlamadan sonraki ilk paket önceki paketin kalıntısını taşır
        }
        let (ch, r) = copy_out(&mut scratch, &mut buf, decoded);
        rate = r;
        start.get_or_insert_with(|| secs_of(packet.ts()));
        let ch = ch as usize;
        out.extend(buf.chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32));
        if out.len() as f64 >= secs * rate as f64 {
            break;
        }
    }
    Some((out, rate, start?))
}

/// Parçanın eşitleme kazancı: önbellekten ya da ölçerek
pub fn track_gain(id: u64, data: &Arc<[u8]>, dur: Duration) -> f32 {
    let level = crate::loudness::cached(id).or_else(|| {
        let m = measure(data, dur)?;
        crate::loudness::remember(id, m.0, m.1);
        Some(m)
    });
    level.map_or(1.0, |(l, p)| crate::loudness::gain_for(l, p))
}

impl Iterator for SymSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if !self.boosted {
            // ilk çağrı ses kartının thread'inde: başka pencereye geçince de kesilmesin
            self.boosted = true;
            boost_audio_callback();
        }
        if self.ended {
            return None;
        }
        let epoch = self.ctl.epoch.load(Relaxed);
        loop {
            if let Some(c) = &self.chunk {
                if c.epoch != epoch {
                    self.chunk = None;
                    continue;
                }
                if self.idx < c.data.len() {
                    let s = c.data[self.idx];
                    self.idx += 1;
                    self.since_store += 1;
                    // sık: otomatik DJ'de yeni parça bu sayaca bakarak başlar (0,7 ms)
                    if self.since_store >= 64 {
                        self.since_store = 0;
                        self.store_pos();
                    }
                    return Some(s);
                }
            }
            // sıradaki parça
            let got = if self.blocking {
                self.rx.recv().map_err(|_| TryRecvError::Disconnected)
            } else {
                self.rx.try_recv()
            };
            match got {
                Ok(c) if c.epoch == epoch && c.end => {
                    self.ended = true;
                    return None;
                }
                Ok(c) if c.epoch == epoch => {
                    self.chunk = Some(c);
                    self.idx = 0;
                    self.store_pos();
                }
                Ok(_) => continue, // sarmadan önceki eski veri
                Err(TryRecvError::Empty) => {
                    // tampon boş: sessizlik ver, ses kartını bekletme (konum ilerlemez)
                    self.chunk = None;
                    self.idx = 0;
                    return Some(0.0);
                }
                Err(TryRecvError::Disconnected) => return None,
            }
        }
    }
}

impl Source for SymSource {
    fn current_frame_len(&self) -> Option<usize> {
        None // kanal/örnekleme hızı parça boyunca sabit
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.total
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        // çözücü thread'i sarar; burada yalnızca istek bırakılır, eski veriler nesil farkıyla atılır
        self.pos_handle().seek(pos);
        self.chunk = None;
        self.idx = 0;
        Ok(())
    }
}

// ---------------------------------------------------------------- otomatik DJ: aynı anda başlama

const CUE_WAITING: u8 = 0;
const CUE_GO: u8 = 1;
const CUE_STARTED: u8 = 2;

/// "Eski parça şuraya gelince başla" işareti
#[derive(Clone)]
pub struct Cue {
    follow: Arc<AtomicU64>,
    at: u64,
    state: Arc<AtomicU8>,
}

impl Cue {
    pub fn started(&self) -> bool {
        self.state.load(Relaxed) == CUE_STARTED
    }
    /// Beklemeyi bırak, hemen başla (eski parça erken bitti)
    pub fn go(&self) {
        let _ = self.state.compare_exchange(CUE_WAITING, CUE_GO, Relaxed, Relaxed);
    }
}

/// İşaret gelene dek sessizlik verir. İki parçayı da aynı karıştırıcı örnek örnek çektiği için yeni parça,
/// eskisinin tam istenen yerinde başlar; ses kartının tampon süresi işe karışmaz.
pub struct CueSource<S> {
    inner: S,
    cue: Option<Cue>,
    idx: u16,
}

impl<S: Source<Item = f32>> CueSource<S> {
    pub fn new(inner: S, cue: Option<Cue>) -> Self {
        Self { inner, cue, idx: 0 }
    }
}

impl<S: Source<Item = f32>> Iterator for CueSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(c) = &self.cue {
            // kanallar karışmasın diye yalnızca kare başında başlanır
            let ready = c.follow.load(Relaxed) >= c.at || c.state.load(Relaxed) == CUE_GO;
            if self.idx != 0 || !ready {
                self.idx = (self.idx + 1) % self.inner.channels().max(1);
                return Some(0.0);
            }
            c.state.store(CUE_STARTED, Relaxed);
            self.cue = None;
        }
        self.inner.next()
    }
}

impl<S: Source<Item = f32>> Source for CueSource<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_turkish_tags_are_repaired() {
        assert_eq!(latin5("Þebnem Ferah - Sil Baþtan"), "Şebnem Ferah - Sil Baştan");
        assert_eq!(
            latin5("Ýki Yabancý, ýþýk ve daðlar"),
            "İki Yabancı, ışık ve dağlar"
        );
        for fine in ["Með suð í eyrum", "Dvořák / Novotný", "Şarkı", "Björk", "plain"] {
            assert_eq!(latin5(fine), fine);
        }
    }

    #[test]
    fn a_crash_in_the_decoder_is_an_error() {
        assert_eq!(guarded(|| Ok(3)), Ok(3));
        assert!(guarded::<()>(|| panic!("bozuk")).is_err());
        assert!(Dec::new(Arc::from([0u8; 64])).is_err());
    }
}
