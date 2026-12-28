//! Rust, cenc.rs, ISO-BMFF CENC (ISO/IEC 23001-7) kutu ayrıştırıcı — fMP4 init + moof/mdat içindeki şifreli örnekleri bulur.
//! Tüm dosya bellekte olduğundan akış/parçalı okuma yoktur; her okuma sınır denetimlidir.

/// Init segmentin (ftyp + moov) sonu ve şifreli izler/örnek girişleri.
#[derive(Clone, Debug, Default)]
pub struct Init {
    /// moov kutusunun bittiği konum; ilk moof buradan başlar.
    pub end: usize,
    /// `enca` örnek girişi kutularının başlangıç konumları (`enca` → `mp4a` değişimi için).
    pub entries: Vec<usize>,
    /// İz başına şifreleme bilgisi.
    pub tracks: Vec<Encrypted>,
}

#[derive(Clone, Copy, Debug)]
pub struct Encrypted {
    pub track: u32,
    /// tenc'teki varsayılan örnek başına IV boyu (genelde 16).
    pub iv_size: u8,
    /// tenc'teki varsayılan KID.
    pub kid: [u8; 16],
}

/// Çözülecek bir şifreli örnek.
pub struct Sample {
    pub start: usize,
    pub len: usize,
    pub iv: [u8; 16],
    /// (açık, şifreli) bayt çiftleri; boşsa örneğin tamamı şifrelidir.
    pub subs: Vec<(u32, u32)>,
}

#[derive(Clone, Copy)]
struct Bx {
    kind: [u8; 4],
    body: usize,
    end: usize,
    total: usize,
}

fn be16(d: &[u8], at: usize) -> Option<u16> {
    let b = d.get(at..at + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn be64(d: &[u8], at: usize) -> Option<u64> {
    let b: [u8; 8] = d.get(at..at + 8)?.try_into().ok()?;
    Some(u64::from_be_bytes(b))
}

fn read_box(d: &[u8], at: usize) -> Option<Bx> {
    let size32 = be32(d, at)? as usize;
    let kind: [u8; 4] = d.get(at + 4..at + 8)?.try_into().ok()?;
    let (body, total) = match size32 {
        0 => (at + 8, d.len().checked_sub(at)?),
        1 => (at + 16, usize::try_from(be64(d, at + 8)?).ok()?),
        0..8 => return None,
        n => (at + 8, n),
    };
    let end = at.checked_add(total)?;
    (body <= end && end <= d.len()).then_some(Bx {
        kind,
        body,
        end,
        total,
    })
}

/// Bir kutunun türü ve toplam boyu (en az 8 baytlık başlık gerekir).
pub fn box_header(head: &[u8]) -> Option<([u8; 4], usize)> {
    let b = read_box(head, 0)?;
    Some((b.kind, b.total))
}

struct Children<'a> {
    d: &'a [u8],
    at: usize,
    end: usize,
}

impl<'a> Children<'a> {
    fn new(d: &'a [u8], body: usize, end: usize) -> Self {
        Self { d, at: body, end }
    }
}

impl Iterator for Children<'_> {
    type Item = (usize, Bx);

    fn next(&mut self) -> Option<Self::Item> {
        if self.at + 8 > self.end {
            return None;
        }
        let bx = read_box(self.d, self.at).filter(|b| b.end <= self.end)?;
        let at = self.at;
        self.at += bx.total;
        Some((at, bx))
    }
}

fn child(d: &[u8], body: usize, end: usize, kind: &[u8; 4]) -> Option<Bx> {
    Children::new(d, body, end)
        .find(|(_, b)| &b.kind == kind)
        .map(|(_, b)| b)
}

fn descendant(d: &[u8], body: usize, end: usize, kind: &[u8; 4]) -> Option<Bx> {
    for (_, b) in Children::new(d, body, end) {
        if &b.kind == kind {
            return Some(b);
        }
        if let Some(found) = descendant(d, b.body, b.end, kind) {
            return Some(found);
        }
    }
    None
}

/// Init segmenti (ftyp/moov) ayrıştırır: moov sonu, `enca` girişleri, iz kimlikleri, IV boyu ve KID.
pub fn read_init(data: &[u8]) -> Result<Init, String> {
    let mut at = 0usize;
    let moov = loop {
        let b = read_box(data, at).ok_or_else(|| "init segmentte moov bulunamadı".to_owned())?;
        if &b.kind == b"moov" {
            break b;
        }
        at += b.total;
        if at >= data.len() {
            return Err("init segmentte moov bulunamadı".to_owned());
        }
    };
    let mut init = Init {
        end: moov.end,
        entries: Vec::new(),
        tracks: Vec::new(),
    };
    for (_, trak) in Children::new(data, moov.body, moov.end).filter(|(_, b)| &b.kind == b"trak") {
        let track = track_id(data, trak.body, trak.end).unwrap_or(0);
        let Some(stsd) = descendant(data, trak.body, trak.end, b"stsd") else {
            continue;
        };
        for (entry_at, entry) in Children::new(data, stsd.body + 8, stsd.end) {
            if &entry.kind != b"enca" {
                continue;
            }
            let (iv_size, kid) = tenc_info(data, entry.body + 28, entry.end).unwrap_or((16, [0u8; 16]));
            init.entries.push(entry_at);
            init.tracks.push(Encrypted { track, iv_size, kid });
        }
    }
    Ok(init)
}

fn track_id(d: &[u8], body: usize, end: usize) -> Option<u32> {
    let tkhd = child(d, body, end, b"tkhd")?;
    let at = match *d.get(tkhd.body)? {
        0 => tkhd.body + 12,
        _ => tkhd.body + 20,
    };
    (at + 4 <= tkhd.end).then(|| be32(d, at)).flatten()
}

/// sinf/schi/tenc → (IV boyu, varsayılan KID). tenc gövdesi: version+flags(4), reserved(1),
/// crypt/skip baytı(1), isProtected(1), iv_size(1), KID(16).
fn tenc_info(d: &[u8], body: usize, end: usize) -> Option<(u8, [u8; 16])> {
    let sinf = child(d, body, end, b"sinf")?;
    let schi = child(d, sinf.body, sinf.end, b"schi")?;
    let tenc = child(d, schi.body, schi.end, b"tenc")?;
    let iv = *d.get(tenc.body + 7)?;
    let kid: [u8; 16] = d.get(tenc.body + 8..tenc.body + 24)?.try_into().ok()?;
    Some((iv, kid))
}

/// `enca` örnek girişlerini `mp4a` olarak yeniden etiketler (şifre çözüldükten sonra).
pub fn unlock(buf: &mut [u8], init: &Init) {
    for &at in &init.entries {
        if let Some(kind) = buf.get_mut(at + 4..at + 8) {
            kind.copy_from_slice(b"mp4a");
        }
    }
}

/// `moof_at` konumundaki fragmentın (moof + mdat) tanımladığı şifreli örnekleri döndürür.
pub fn read_fragment(data: &[u8], moof_at: usize, tracks: &[Encrypted]) -> Result<Vec<Sample>, String> {
    let moof = read_box(data, moof_at).ok_or_else(|| "moof okunamadı".to_owned())?;
    if &moof.kind != b"moof" {
        return Ok(Vec::new());
    }
    let mdat = read_box(data, moof.end).ok_or_else(|| "mdat okunamadı".to_owned())?;
    if &mdat.kind != b"mdat" {
        return Err("moof'tan sonra mdat yok".to_owned());
    }
    let mut samples = Vec::new();
    for (_, traf) in Children::new(data, moof.body, moof.end).filter(|(_, b)| &b.kind == b"traf") {
        let Some(tfhd) = child(data, traf.body, traf.end, b"tfhd") else {
            continue;
        };
        let track = be32(data, tfhd.body + 4).unwrap_or(0);
        let Some(enc) = tracks
            .iter()
            .find(|t| t.track == track)
            .or_else(|| tracks.first().filter(|_| tracks.len() == 1))
        else {
            continue;
        };
        let Some(trun) = child(data, traf.body, traf.end, b"trun") else {
            continue;
        };
        let tfhd_flags = be32(data, tfhd.body).unwrap_or(0) & 0x00ff_ffff;
        let mut base: u64 = moof_at as u64;
        let mut tp = tfhd.body + 8;
        if tfhd_flags & 0x1 != 0 {
            base = be64(data, tp).unwrap_or(base);
            tp += 8;
        }
        if tfhd_flags & 0x2 != 0 {
            tp += 4;
        }
        if tfhd_flags & 0x8 != 0 {
            tp += 4;
        }
        let default_size = if tfhd_flags & 0x10 != 0 {
            be32(data, tp).filter(|s| *s > 0)
        } else {
            None
        };

        let flags = be32(data, trun.body).unwrap_or(0) & 0x00ff_ffff;
        let count = be32(data, trun.body + 4).unwrap_or(0) as usize;
        if count == 0 || count > (1 << 22) {
            continue;
        }
        let mut tp2 = trun.body + 8;
        let offset = if flags & 0x1 != 0 {
            let v = be32(data, tp2).unwrap_or(0) as i32 as i64;
            tp2 += 4;
            v
        } else {
            0
        };
        if flags & 0x4 != 0 {
            tp2 += 4;
        }
        let mut sizes = Vec::with_capacity(count);
        for _ in 0..count {
            if flags & 0x100 != 0 {
                tp2 += 4;
            }
            let size = if flags & 0x200 != 0 {
                let s = be32(data, tp2).ok_or_else(|| "trun kesik".to_owned())?;
                tp2 += 4;
                s
            } else {
                default_size.ok_or_else(|| "trun örnek boyu yok".to_owned())?
            };
            if flags & 0x400 != 0 {
                tp2 += 4;
            }
            if flags & 0x800 != 0 {
                tp2 += 4;
            }
            if tp2 > trun.end {
                return Err("trun kesik".to_owned());
            }
            sizes.push(size);
        }

        let start = i64::try_from(base)
            .ok()
            .and_then(|b| b.checked_add(offset))
            .and_then(|s| usize::try_from(s).ok())
            .filter(|s| *s >= mdat.body && *s <= mdat.end)
            .ok_or_else(|| {
                format!(
                    "trun örnekleri mdat dışına işaret ediyor (base={base}, offset={offset}, mdat={}..{})",
                    mdat.body, mdat.end
                )
            })?;

        let (ivs, mut subs_all) = match child(data, traf.body, traf.end, b"senc") {
            Some(senc) => read_senc(data, &senc, enc.iv_size, count)?,
            None => (Vec::new(), Vec::new()),
        };
        let mut at = start;
        let mut iv = [0u8; 16];
        for (i, size) in sizes.iter().enumerate() {
            let len = *size as usize;
            if let Some(found) = ivs.get(i) {
                iv = *found;
            }
            let end = at.checked_add(len).ok_or_else(|| "örnek boyu taştı".to_owned())?;
            if end > mdat.end {
                return Err("örnek mdat sonunu aşıyor".to_owned());
            }
            if len > 0 {
                samples.push(Sample {
                    start: at,
                    len,
                    iv,
                    subs: subs_all.get_mut(i).map(std::mem::take).unwrap_or_default(),
                });
            }
            at = end;
        }
    }
    Ok(samples)
}

/// `moof` + arkasındaki `mdat` bittikten sonra sıradaki kutunun konumu.
pub fn fragment_end(data: &[u8], moof_at: usize) -> usize {
    let Some(moof) = read_box(data, moof_at) else {
        return data.len();
    };
    match read_box(data, moof.end) {
        Some(mdat) => mdat.end,
        None => moof.end,
    }
}

type Senc = (Vec<[u8; 16]>, Vec<Vec<(u32, u32)>>);

fn read_senc(data: &[u8], senc: &Bx, iv_size: u8, samples: usize) -> Result<Senc, String> {
    let flags = be32(data, senc.body).unwrap_or(0) & 0x00ff_ffff;
    let count = be32(data, senc.body + 4).unwrap_or(0) as usize;
    if count != samples {
        return Err(format!("senc {count} IV veriyor, trun {samples} örnek"));
    }
    let raw = data
        .get(senc.body + 8..senc.end)
        .ok_or_else(|| "senc kesik".to_owned())?;
    let sub = flags & 0x2 != 0;
    let mut at = 0usize;
    let mut ivs = Vec::with_capacity(count);
    let mut subs = Vec::with_capacity(count);
    for _ in 0..count {
        if iv_size > 0 {
            let n = iv_size as usize;
            let mut iv = [0u8; 16];
            let src = raw.get(at..at + n).ok_or_else(|| "senc IV kesik".to_owned())?;
            iv[..n.min(16)].copy_from_slice(&src[..n.min(16)]);
            ivs.push(iv);
            at += n;
        } else {
            ivs.push([0u8; 16]);
        }
        if sub {
            let runs = be16(raw, at).ok_or_else(|| "senc alt örnek sayısı kesik".to_owned())? as usize;
            at += 2;
            let mut pattern = Vec::with_capacity(runs);
            for _ in 0..runs {
                let clear = be16(raw, at).ok_or_else(|| "senc alt örnek kesik".to_owned())? as u32;
                let enc = be32(raw, at + 2).ok_or_else(|| "senc alt örnek kesik".to_owned())?;
                pattern.push((clear, enc));
                at += 6;
            }
            subs.push(pattern);
        } else {
            subs.push(Vec::new());
        }
    }
    Ok((ivs, subs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    #[test]
    fn parses_init_and_fragment() {
        let tenc = boxed(
            b"tenc",
            &[0, 0, 0, 0, 0, 0, 1, 16, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        );
        let schi = boxed(b"schi", &tenc);
        let sinf = boxed(b"sinf", &schi);
        let mut entry = vec![0u8; 28];
        entry.extend_from_slice(&sinf);
        let enca = boxed(b"enca", &entry);
        let stsd_body = [0u8; 8].into_iter().chain(enca.clone()).collect::<Vec<_>>();
        let stsd = boxed(b"stsd", &stsd_body);
        let mut tkhd_body = vec![0u8; 12];
        tkhd_body.extend_from_slice(&1u32.to_be_bytes());
        let tkhd = boxed(b"tkhd", &tkhd_body);
        let trak = boxed(b"trak", &[tkhd, stsd].concat());
        let moov = boxed(b"moov", &trak);
        let init = read_init(&moov).unwrap();
        assert_eq!(init.entries.len(), 1);
        assert_eq!(init.tracks[0].iv_size, 16);
        assert_eq!(init.tracks[0].kid[0..4], [1, 2, 3, 4]);

        let iv = [7u8; 16];
        let payload = [9u8; 20];
        let mut senc_body = vec![0, 0, 0, 0];
        senc_body.extend_from_slice(&1u32.to_be_bytes());
        senc_body.extend_from_slice(&iv);
        let senc = boxed(b"senc", &senc_body);
        let mut tfhd_body = vec![0, 0, 0, 0x10];
        tfhd_body.extend_from_slice(&1u32.to_be_bytes());
        tfhd_body.extend_from_slice(&(20u32).to_be_bytes());
        let tfhd = boxed(b"tfhd", &tfhd_body);
        // trun gövdesi 12 bayt (başlık 8 + flags/version 4 + count 4 + data_offset 4).
        // data_offset moof başından mdat gövdesine: moof (8) + traf başlığı (8) + çocuklar + mdat başlığı (8).
        let offset = (8 + 8 + tfhd.len() + senc.len() + 8 + 12 + 8) as u32;
        let mut trun_body = vec![0, 0, 0, 0x1];
        trun_body.extend_from_slice(&1u32.to_be_bytes());
        trun_body.extend_from_slice(&offset.to_be_bytes());
        let trun = boxed(b"trun", &trun_body);
        let traf = boxed(b"traf", &[tfhd, senc, trun].concat());
        let moof = boxed(b"moof", &traf);
        let mdat = boxed(b"mdat", &payload);
        let mut file = moov;
        file.extend_from_slice(&moof);
        file.extend_from_slice(&mdat);
        let init = read_init(&file).unwrap();
        let samples = read_fragment(&file, init.end, &init.tracks).unwrap();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].len, 20);
        assert_eq!(samples[0].iv, iv);
        assert_eq!(&file[samples[0].start..samples[0].start + 20], &payload);
    }
}
