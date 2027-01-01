//! Rust, capture.rs, bilgisayarda çalan sesi ya da mikrofonu birkaç saniyeliğine dinler — Windows'ta WASAPI (hoparlöre
//! gidenin kopyası), Linux'ta parec. Ses diske yazılmaz, yalnızca parmak izi çıkarılana dek bellekte durur.

use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum From {
    /// bilgisayarda çalan
    #[default]
    Speakers,
    Mic,
}

/// Şimdiye kadar duyulan, tek kanal
#[derive(Default)]
pub struct Tape {
    pub rate: u32,
    pub pcm: Vec<f32>,
}

/// Çok kanallı örnekleri tek kanala indir
pub fn mono(x: &[f32], channels: usize) -> impl Iterator<Item = f32> + '_ {
    let n = channels.max(1);
    x.chunks_exact(n).map(move |f| f.iter().sum::<f32>() / n as f32)
}

/// Bu sistemde dinlenebilir mi
pub fn supported() -> bool {
    imp::supported()
}

/// `stop` olana dek `tape`e yazar
pub fn record(from: From, tape: &Mutex<Tape>, stop: &AtomicBool) -> Result<(), String> {
    imp::record(from, tape, stop)
}

#[cfg(not(windows))]
mod imp {
    use super::{From, Tape};
    use crate::fingerprint::RATE;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    pub fn supported() -> bool {
        static HAS: OnceLock<bool> = OnceLock::new();
        *HAS.get_or_init(|| {
            let c = Command::new("parec")
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            c.is_ok_and(|s| s.success())
        })
    }

    pub fn record(from: From, tape: &Mutex<Tape>, stop: &AtomicBool) -> Result<(), String> {
        let device = match from {
            From::Speakers => "@DEFAULT_MONITOR@",
            From::Mic => "@DEFAULT_SOURCE@",
        };
        let mut child = Command::new("parec")
            .args(["--format=s16le", "--channels=1", "--latency-msec=60"])
            .arg(format!("--rate={RATE}"))
            .arg(format!("--device={device}"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let Some(mut out) = child.stdout.take() else {
            return Err("parec".into());
        };
        tape.lock().unwrap().rate = RATE;
        let over = AtomicBool::new(false);
        std::thread::scope(|s| {
            // ses gelmezken okuma bekler: durdurmayı başka thread yapar
            s.spawn(|| {
                while !stop.load(Relaxed) && !over.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(40));
                }
                let _ = child.kill();
                let _ = child.wait();
            });
            let mut buf = [0u8; 3200];
            let mut had = 0;
            while let Ok(n @ 1..) = out.read(&mut buf[had..]) {
                had += n;
                let whole = had / 2 * 2;
                let pcm = buf[..whole]
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0);
                tape.lock().unwrap().pcm.extend(pcm);
                buf.copy_within(whole..had, 0);
                had -= whole;
            }
            over.store(true, Relaxed);
        });
        match !stop.load(Relaxed) && tape.lock().unwrap().pcm.is_empty() {
            true => Err(t!("Ses aygıtı açılamadı", "Couldn't open the audio device").into()),
            false => Ok(()),
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::{mono, From, Tape};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::Mutex;
    use std::time::Duration;
    use windows::core::Result;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    /// Arabelleğin uzunluğu, 100 ns
    const SECOND: i64 = 10_000_000;
    /// GetBuffer bayrağı: paket sessiz, içeriğine bakma
    const SILENT: u32 = 2;

    pub fn supported() -> bool {
        true
    }

    pub fn record(from: From, tape: &Mutex<Tape>, stop: &AtomicBool) -> std::result::Result<(), String> {
        unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let r = listen(from, tape, stop);
            if com {
                CoUninitialize();
            }
            r.map_err(|e| match from {
                From::Mic => t!(
                    "Mikrofon açılamadı; Windows'ta masaüstü uygulamalarına mikrofon izni kapalı olabilir",
                    "Couldn't open the microphone; Windows may be blocking it for desktop apps"
                )
                .to_owned(),
                From::Speakers => tf!(
                    "Ses aygıtı açılamadı: {}",
                    "Couldn't open the audio device: {}",
                    e.message()
                ),
            })
        }
    }

    /// Paketteki örneklerin biçimi
    #[derive(Clone, Copy)]
    enum Kind {
        F32,
        I16,
        I24,
        I32,
    }

    unsafe fn kind_of(f: *const WAVEFORMATEX) -> Kind {
        let (tag, bits, extra) = ((*f).wFormatTag, (*f).wBitsPerSample, (*f).cbSize);
        // genişletilmiş biçimde asıl tür, arkadaki GUID'in ilk sayısı
        let tag = if tag == 0xfffe && extra >= 22 {
            (f as *const u8).add(24).cast::<u16>().read_unaligned()
        } else {
            tag
        };
        match (tag, bits) {
            (3, _) => Kind::F32,
            (_, 16) => Kind::I16,
            (_, 24) => Kind::I24,
            _ => Kind::I32,
        }
    }

    unsafe fn samples(data: *const u8, n: usize, kind: Kind) -> Vec<f32> {
        match kind {
            Kind::F32 => (0..n)
                .map(|i| data.cast::<f32>().add(i).read_unaligned())
                .collect(),
            Kind::I16 => (0..n)
                .map(|i| data.cast::<i16>().add(i).read_unaligned() as f32 / 32_768.0)
                .collect(),
            Kind::I24 => (0..n)
                .map(|i| {
                    let b = data.add(i * 3);
                    i32::from_le_bytes([0, *b, *b.add(1), *b.add(2)]) as f32 / 2_147_483_648.0
                })
                .collect(),
            Kind::I32 => (0..n)
                .map(|i| data.cast::<i32>().add(i).read_unaligned() as f32 / 2_147_483_648.0)
                .collect(),
        }
    }

    unsafe fn listen(from: From, tape: &Mutex<Tape>, stop: &AtomicBool) -> Result<()> {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let (flow, flags) = match from {
            From::Speakers => (eRender, AUDCLNT_STREAMFLAGS_LOOPBACK),
            From::Mic => (eCapture, 0),
        };
        let client: IAudioClient = devices
            .GetDefaultAudioEndpoint(flow, eConsole)?
            .Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let (rate, channels, kind) = (
            (*format).nSamplesPerSec,
            (*format).nChannels as usize,
            kind_of(format),
        );
        let ready = client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, SECOND, 0, format, None);
        CoTaskMemFree(Some(format as *const _));
        ready?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        tape.lock().unwrap().rate = rate;
        while !stop.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let n = frames as usize;
                let mut t = tape.lock().unwrap();
                if flags & SILENT != 0 || data.is_null() {
                    t.pcm.extend(std::iter::repeat(0.0).take(n));
                } else {
                    let x = samples(data, n * channels, kind);
                    t.pcm.extend(mono(&x, channels));
                }
                drop(t);
                capture.ReleaseBuffer(frames)?;
            }
        }
        client.Stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_are_averaged() {
        let v: Vec<f32> = mono(&[1.0, 0.0, 0.5, 0.5, -1.0, 1.0, 9.0], 2).collect();
        assert_eq!(v, [0.5, 0.5, 0.0]);
        assert_eq!(mono(&[1.0, 2.0], 1).count(), 2);
    }
}
