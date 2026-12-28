//! Rust, lastfm.rs, Last.fm "scrobble": dinlenen parçaları kullanıcının Last.fm profiline işler.
//! Kullanıcı kendi API anahtarını/gizli anahtarını girer (last.fm/api/account/create), masaüstü yetki akışı:
//! auth.getToken → tarayıcıda onay → auth.getSession. İstekler md5 imzalıdır.

use crate::util::md5_hex;
use serde_json::Value;

const API: &str = "https://ws.audioscrobbler.com/2.0/";

pub type Res<T> = Result<T, String>;

#[derive(Clone)]
pub struct Creds {
    pub key: String,
    pub secret: String,
    pub session: String,
}

/// Parametreleri anahtara göre sırala, art arda ekle, gizli anahtarı ekle, md5
fn sign(params: &[(&str, String)], secret: &str) -> String {
    let mut p: Vec<&(&str, String)> = params
        .iter()
        .filter(|(k, _)| *k != "format" && *k != "callback")
        .collect();
    p.sort_by(|a, b| a.0.cmp(b.0));
    let mut s = String::new();
    for (k, v) in p {
        s.push_str(k);
        s.push_str(v);
    }
    s.push_str(secret);
    md5_hex(s.as_bytes())
}

fn call(params: Vec<(&str, String)>, secret: &str, post: bool) -> Res<Value> {
    let sig = sign(&params, secret);
    let mut all = params;
    all.push(("api_sig", sig));
    all.push(("format", "json".into()));
    let pairs: Vec<(&str, &str)> = all.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let resp = if post {
        crate::net::agent().post(API).send_form(&pairs)
    } else {
        let mut req = crate::net::agent().get(API);
        for (k, v) in &pairs {
            req = req.query(k, v);
        }
        req.call()
    };
    let v: Value = match resp {
        Ok(r) => r.into_json().map_err(|e| e.to_string())?,
        Err(ureq::Error::Status(_, r)) => r.into_json().map_err(|e| e.to_string())?,
        Err(e) => return Err(e.to_string()),
    };
    if let Some(code) = v["error"].as_i64() {
        let msg = v["message"].as_str().unwrap_or("");
        return Err(format!("Last.fm {code}: {msg}"));
    }
    Ok(v)
}

/// 1. adım: onay jetonu
pub fn get_token(key: &str, secret: &str) -> Res<String> {
    let v = call(
        vec![("method", "auth.getToken".into()), ("api_key", key.into())],
        secret,
        false,
    )?;
    v["token"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "token yok".into())
}

/// 2. adım: kullanıcının tarayıcıda açacağı onay sayfası
pub fn auth_url(key: &str, token: &str) -> String {
    format!("https://www.last.fm/api/auth/?api_key={key}&token={token}")
}

/// 3. adım: onaydan sonra kalıcı oturum → (oturum anahtarı, kullanıcı adı)
pub fn get_session(key: &str, secret: &str, token: &str) -> Res<(String, String)> {
    let v = call(
        vec![
            ("method", "auth.getSession".into()),
            ("api_key", key.into()),
            ("token", token.into()),
        ],
        secret,
        false,
    )?;
    let s = &v["session"];
    match (s["key"].as_str(), s["name"].as_str()) {
        (Some(k), Some(n)) => Ok((k.to_owned(), n.to_owned())),
        _ => Err("oturum alınamadı".into()),
    }
}

pub fn now_playing(c: &Creds, artist: &str, track: &str, dur_s: u64) -> Res<()> {
    call(
        vec![
            ("method", "track.updateNowPlaying".into()),
            ("api_key", c.key.clone()),
            ("sk", c.session.clone()),
            ("artist", artist.into()),
            ("track", track.into()),
            ("duration", dur_s.to_string()),
        ],
        &c.secret,
        true,
    )
    .map(|_| ())
}

/// `ts`: parçanın başladığı an (unix sn)
pub fn scrobble(c: &Creds, artist: &str, track: &str, ts: i64, dur_s: u64) -> Res<()> {
    let v = call(
        vec![
            ("method", "track.scrobble".into()),
            ("api_key", c.key.clone()),
            ("sk", c.session.clone()),
            ("artist[0]", artist.into()),
            ("track[0]", track.into()),
            ("timestamp[0]", ts.to_string()),
            ("duration[0]", dur_s.to_string()),
        ],
        &c.secret,
        true,
    )?;
    // Last.fm yoksaydıysa (ör. çok kısa) nedenini bildir
    let ignored = v["scrobbles"]["@attr"]["ignored"].as_u64().unwrap_or(0);
    if ignored > 0 {
        let why = v["scrobbles"]["scrobble"]["ignoredMessage"]["#text"]
            .as_str()
            .unwrap_or("");
        return Err(format!("Last.fm yoksaydı: {why}"));
    }
    Ok(())
}

/// Last.fm kuralı: 30 sn'den uzun parça, yarısı ya da 4 dakikası dinlendiyse
pub fn should_scrobble(duration_ms: u64, listened_ms: u64) -> bool {
    duration_ms > 30_000 && listened_ms >= (duration_ms / 2).min(240_000)
}
