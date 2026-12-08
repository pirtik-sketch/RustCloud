//! Rust, audio.rs, symphonia → rodio Source köprüsü; fMP4 (fragmented) AAC + MP3, sarma = yeniden aç + paket atla
//!
//! rodio 0.20'nin kendi Decoder'ı fragmented MP4'te init sırasında seek'e çalışıp
//! `unreachable!` ile panic atıyor (decoder/symphonia.rs:45), o yüzden kullanılmıyor.

use rodio::source::SeekError;
use rodio::Source;
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::codecs::{Decoder as SymDecoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::TimeBase;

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

pub struct SymSource {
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
    /// çıkışa verilen örnek sayısı (interleaved); hızdan bağımsız gerçek konum için
    consumed: u64,
    counter: Arc<AtomicU64>,
}

/// SymSource'un konumunu dışarıdan okumak için (ses thread'i hız değişse de doğru konumu verir)
#[derive(Clone)]
pub struct PosHandle {
    counter: Arc<AtomicU64>,
    pub rate: u32,
    pub channels: u16,
}

impl PosHandle {
    pub fn get(&self) -> Duration {
        let frames = self.counter.load(Relaxed) / self.channels.max(1) as u64;
        Duration::from_secs_f64(frames as f64 / self.rate.max(1) as f64)
    }
}

impl SymSource {
    pub fn pos_handle(&self) -> PosHandle {
        PosHandle {
            counter: self.counter.clone(),
            rate: self.rate,
            channels: self.channels,
        }
    }

    pub fn total(&self) -> Option<Duration> {
        self.total
    }

    pub fn new(bytes: Vec<u8>) -> Result<Self, String> {
        let data: Arc<[u8]> = bytes.into();
        let o = open(&data)?;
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
            consumed: 0,
            counter: Arc::new(AtomicU64::new(0)),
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
    fn seek_to(&mut self, target: Duration) -> Result<(), String> {
        let o = open(&self.data)?;
        self.format = o.format;
        self.decoder = o.decoder;
        self.track_id = o.track_id;
        self.time_base = o.time_base;
        self.buf.clear();
        self.pos = 0;
        let target_s = target.as_secs_f64();
        self.consumed = (target_s * self.rate as f64) as u64 * self.channels as u64;
        self.counter.store(self.consumed, Relaxed);
        loop {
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
    (spec.channels.count().max(1) as u16, spec.rate)
}

impl Iterator for SymSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buf.len() && !self.refill() {
            return None;
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        self.consumed += 1;
        if self.consumed % 512 == 0 {
            self.counter.store(self.consumed, Relaxed);
        }
        Some(s)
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
        self.seek_to(pos).map_err(|_| SeekError::NotSupported {
            underlying_source: std::any::type_name::<Self>(),
        })
    }
}
