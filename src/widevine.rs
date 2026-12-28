//! Rust, widevine.rs, saf Rust Widevine L3 istemcisi: gömülü .wvd cihazı ile lisans challenge'ı üretir,
//! lisansı çözer, CENC örneklerini AES-128-CTR ile açar. Tarayıcı/CDM bileşeni gerekmez.

use aes::cipher::BlockCipherEncrypt;
use aes::Aes128;

use crate::sc::Res;

/// AES-128-CTR (big-endian sayaç); `ctr` crate'i yerine elle yazılmıştır.
struct Aes128Ctr {
    cipher: Aes128,
    ctr: [u8; 16],
    buf: [u8; 16],
    pos: usize,
}

impl Aes128Ctr {
    fn new(key: &[u8; 16], iv: &[u8; 16]) -> Self {
        use aes::cipher::KeyInit;
        Self {
            cipher: Aes128::new(key.into()),
            ctr: *iv,
            buf: [0u8; 16],
            pos: 16, // tampon boş, ilk kullanımda yenilenecek
        }
    }

    fn apply_keystream(&mut self, data: &mut [u8]) {
        for b in data.iter_mut() {
            if self.pos >= 16 {
                self.buf = self.ctr;
                let block: &mut aes::cipher::Array<u8, _> = (&mut self.buf).try_into().unwrap();
                self.cipher.encrypt_block(block);
                // big-endian sayaç artır
                for i in (0..16).rev() {
                    self.ctr[i] = self.ctr[i].wrapping_add(1);
                    if self.ctr[i] != 0 {
                        break;
                    }
                }
                self.pos = 0;
            }
            *b ^= self.buf[self.pos];
            self.pos += 1;
        }
    }
}

/// Gömülü Android L3 cihazı (musicdl deposundaki public .wvd).
const DEVICE_WVD: &[u8] = include_bytes!("../assets/device.wvd");

const LICENSE_URL: &str = "https://license.media-streaming.soundcloud.cloud/playback/widevine";

fn post_license(token: &str, challenge: &[u8], http: &ureq::Agent) -> Res<Vec<u8>> {
    let resp = http
        .post(LICENSE_URL)
        .query("license_token", token)
        .set("Accept", "*/*")
        .set("Content-Type", "application/octet-stream")
        .set("Origin", "https://soundcloud.com")
        .set("Referer", "https://soundcloud.com/")
        .send_bytes(challenge);
    let resp = match resp {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let body = r.into_string().unwrap_or_default();
            let snip: String = body.chars().take(160).collect();
            return Err(tf!(
                "lisans sunucusu HTTP {code} döndü: {snip}",
                "the license server answered HTTP {code}: {snip}"
            ));
        }
        Err(e) => {
            return Err(tf!(
                "lisans sunucusuna ulaşılamadı: {e}",
                "couldn't reach the license server: {e}"
            ))
        }
    };
    let mut license = Vec::new();
    use std::io::Read;
    resp.into_reader()
        .take(1024 * 1024)
        .read_to_end(&mut license)
        .map_err(|e| tf!("lisans okunamadı: {e}", "couldn't read the license: {e}"))?;
    if license.is_empty() {
        return Err(tf!(
            "lisans sunucusu boş yanıt verdi",
            "the license server returned nothing"
        ));
    }
    Ok(license)
}

/// Verilen KID için içerik anahtarını (16 bayt) lisans sunucusundan alır.
fn content_key(kid: &[u8; 16], pssh: &[u8], token: &str, http: &ureq::Agent) -> Res<[u8; 16]> {
    let device = widevine::Device::read_wvd(DEVICE_WVD)
        .map_err(|e| tf!("Widevine cihazı okunamadı: {e}", "couldn't read the Widevine device: {e}"))?;
    let cdm = widevine::Cdm::new(device);
    let pssh = widevine::Pssh::from_bytes(pssh)
        .map_err(|e| tf!("PSSH ayrıştırılamadı: {e}", "couldn't parse the PSSH: {e}"))?;
    let request = cdm
        .open()
        .get_license_request(pssh, widevine::LicenseType::STREAMING)
        .map_err(|e| tf!("lisans isteği kurulamadı: {e}", "couldn't build the license request: {e}"))?;
    let challenge = request
        .challenge()
        .map_err(|e| tf!("challenge üretilemedi: {e}", "couldn't build the challenge: {e}"))?;
    let license = post_license(token, &challenge, http)?;
    let keys = request
        .get_keys(&license)
        .map_err(|e| tf!("lisans açılamadı: {e}", "couldn't unlock the license: {e}"))?;
    let key = keys
        .content_key(kid)
        .map_err(|e| tf!("lisans içerik anahtarı içermiyor: {e}", "the license has no content key: {e}"))?;
    key.key
        .as_slice()
        .try_into()
        .map_err(|_| tf!("içerik anahtarı 16 bayt değil", "the content key is not 16 bytes"))
}

/// Bir CENC örneğini AES-128-CTR ile çözer; `subs` boşsa tüm örnek şifrelidir.
fn decrypt_one(data: &[u8], key: &[u8; 16], iv: &[u8; 16], subs: &[(u32, u32)]) -> Res<Vec<u8>> {
    let mut out = data.to_vec();
    let mut cipher = Aes128Ctr::new(key, iv);
    if subs.is_empty() {
        cipher.apply_keystream(&mut out);
        return Ok(out);
    }
    // Alt örneklerde sayaç yalnızca şifreli baytlar üzerinde ilerler.
    let mut pos = 0usize;
    for &(clear, enc) in subs {
        pos = pos
            .checked_add(clear as usize)
            .ok_or_else(|| tf!("alt örnek boyu taştı", "subsample length overflow"))?;
        let end = pos
            .checked_add(enc as usize)
            .filter(|e| *e <= out.len())
            .ok_or_else(|| tf!("alt örnek veri dışına taştı", "subsample runs past the sample"))?;
        cipher.apply_keystream(&mut out[pos..end]);
        pos = end;
    }
    Ok(out)
}

/// Widevine şifreli fMP4 akışını çözer: tüm parçaları ayrıştırır, lisansı alır, örnekleri açar, `enca`→`mp4a`.
pub fn decrypt_stream(
    buf: &mut [u8],
    key_id: &[u8],
    pssh: &[u8],
    token: &str,
    http: &ureq::Agent,
) -> Res<()> {
    let init = crate::cenc::read_init(buf)?;
    let mut kid = [0u8; 16];
    if key_id.len() == 16 {
        kid.copy_from_slice(key_id);
    } else if let Some(t) = init.tracks.first() {
        kid = t.kid;
    } else {
        return Err(tf!(
            "DRM anahtar kimliği bulunamadı",
            "no DRM key id available"
        ));
    }
    let mut fragments = Vec::new();
    let mut at = init.end;
    while at + 8 <= buf.len() {
        let Some((kind, size)) = crate::cenc::box_header(&buf[at..]) else {
            break;
        };
        if &kind != b"moof" {
            at += size.max(8);
            continue;
        }
        let samples = crate::cenc::read_fragment(buf, at, &init.tracks)?;
        fragments.push(samples);
        let next = crate::cenc::fragment_end(buf, at);
        if next <= at {
            break;
        }
        at = next;
    }
    if fragments.iter().all(|f| f.is_empty()) {
        return Err(tf!(
            "DRM akışında çözülecek örnek yok",
            "the DRM stream has no samples to decrypt"
        ));
    }
    let key = content_key(&kid, pssh, token, http)?;
    for samples in &fragments {
        for s in samples {
            if s.len == 0 {
                continue;
            }
            let enc = &buf[s.start..s.start + s.len];
            let clear = decrypt_one(enc, &key, &s.iv, &s.subs)?;
            if clear.len() != s.len {
                return Err(tf!(
                    "çözülen örnek boyutu uyuşmuyor",
                    "the decrypted sample has the wrong size"
                ));
            }
            buf[s.start..s.start + s.len].copy_from_slice(&clear);
        }
    }
    crate::cenc::unlock(buf, &init);
    Ok(())
}
