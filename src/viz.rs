//! Rust, viz.rs, görselleştirici için ses örneklerini yakalar (mono, son ~4096 örnek) ve spektrum hesaplar

use crate::util::{fft_magnitudes, spectrum_bands};
use rodio::source::SeekError;
use rodio::Source;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const KEEP: usize = 4096;
const BATCH: usize = 256;
pub const FFT_N: usize = 2048;

pub struct Tap {
    buf: Mutex<VecDeque<f32>>,
    rate: AtomicU32,
}

impl Tap {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            buf: Mutex::new(VecDeque::with_capacity(KEEP)),
            rate: AtomicU32::new(44_100),
        })
    }

    /// Son `n` mono örnek (eksikse başı sıfırla doldurulur).
    pub fn latest(&self, n: usize) -> Vec<f32> {
        let b = self.buf.lock().unwrap();
        let take = n.min(b.len());
        let mut out = vec![0.0; n - take];
        out.extend(b.iter().skip(b.len() - take).copied());
        out
    }

    pub fn rate(&self) -> u32 {
        self.rate.load(Ordering::Relaxed)
    }

    pub fn clear(&self) {
        self.buf.lock().unwrap().clear();
    }

    /// Spektrum: `bands` adet 0..1 değer
    pub fn spectrum(&self, bands: usize) -> Vec<f32> {
        let samples = self.latest(FFT_N);
        spectrum_bands(&fft_magnitudes(&samples), self.rate(), bands)
    }
}

pub struct TapSource<S: Source<Item = f32>> {
    inner: S,
    tap: Arc<Tap>,
    channels: usize,
    idx: usize,
    acc: f32,
    pending: Vec<f32>,
}

impl<S: Source<Item = f32>> TapSource<S> {
    pub fn new(inner: S, tap: Arc<Tap>) -> Self {
        tap.rate.store(inner.sample_rate(), Ordering::Relaxed);
        tap.clear();
        let channels = inner.channels().max(1) as usize;
        Self {
            inner,
            tap,
            channels,
            idx: 0,
            acc: 0.0,
            pending: Vec::with_capacity(BATCH),
        }
    }

    fn flush(&mut self) {
        // ses thread'ini bekletmemek için try_lock; meşgulse bu parti atlanır
        if let Ok(mut b) = self.tap.buf.try_lock() {
            b.extend(self.pending.iter().copied());
            let extra = b.len().saturating_sub(KEEP);
            b.drain(..extra);
        }
        self.pending.clear();
    }
}

impl<S: Source<Item = f32>> Iterator for TapSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let x = self.inner.next()?;
        self.acc += x;
        self.idx += 1;
        if self.idx == self.channels {
            self.pending.push(self.acc / self.channels as f32);
            self.acc = 0.0;
            self.idx = 0;
            if self.pending.len() >= BATCH {
                self.flush();
            }
        }
        Some(x)
    }
}

impl<S: Source<Item = f32>> Source for TapSource<S> {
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
        self.idx = 0;
        self.acc = 0.0;
        self.pending.clear();
        self.tap.clear();
        self.inner.try_seek(pos)
    }
}
