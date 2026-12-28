//! Rust, listenbrainz.rs, ListenBrainz'e dinleme gönderme — kullanıcı listenbrainz.org/settings sayfasındaki
//! anahtarını yapıştırır; "şimdi çalıyor" ve dinleme kayıtları JSON olarak gönderilir.

use serde_json::{json, Value};

const API: &str = "https://api.listenbrainz.org/1";

pub type Res<T> = Result<T, String>;

/// Gönderilecek dinlemenin bilgisi
pub struct Listen {
    pub artist: String,
    pub title: String,
    pub url: Option<String>,
    pub duration_ms: u64,
}

fn payload(l: &Listen, listened_at: Option<i64>) -> Value {
    let mut info = json!({
        "media_player": "RustCloud",
        "submission_client": "RustCloud",
        "submission_client_version": env!("APP_VERSION"),
        "music_service": "soundcloud.com",
        "duration_ms": l.duration_ms,
    });
    if let (Some(u), Some(m)) = (&l.url, info.as_object_mut()) {
        m.insert("origin_url".into(), json!(u));
    }
    let mut item = json!({
        "track_metadata": {
            "artist_name": l.artist,
            "track_name": l.title,
            "additional_info": info,
        },
    });
    if let (Some(ts), Some(m)) = (listened_at, item.as_object_mut()) {
        m.insert("listened_at".into(), json!(ts));
    }
    json!({
        "listen_type": if listened_at.is_some() { "single" } else { "playing_now" },
        "payload": [item],
    })
}

fn error_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(401, _) => t!(
            "ListenBrainz anahtarı kabul edilmedi",
            "ListenBrainz rejected the token"
        )
        .into(),
        ureq::Error::Status(code, r) => {
            let v: Value = r.into_json().unwrap_or(Value::Null);
            format!("ListenBrainz {code}: {}", v["error"].as_str().unwrap_or(""))
        }
        e => e.to_string(),
    }
}

/// Anahtarı doğrular → kullanıcı adı
pub fn validate(token: &str) -> Res<String> {
    let v: Value = crate::net::agent()
        .get(&format!("{API}/validate-token"))
        .set("Authorization", &format!("Token {token}"))
        .call()
        .map_err(error_text)?
        .into_json()
        .map_err(|e| e.to_string())?;
    match (v["valid"].as_bool(), v["user_name"].as_str()) {
        (Some(true), Some(n)) => Ok(n.to_owned()),
        _ => Err(t!(
            "ListenBrainz anahtarı geçersiz",
            "The ListenBrainz token is not valid"
        )
        .into()),
    }
}

/// `listened_at` None ise "şimdi çalıyor"
pub fn submit(token: &str, l: &Listen, listened_at: Option<i64>) -> Res<()> {
    crate::net::agent()
        .post(&format!("{API}/submit-listens"))
        .set("Authorization", &format!("Token {token}"))
        .send_json(payload(l, listened_at))
        .map(|_| ())
        .map_err(error_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_shape() {
        let l = Listen {
            artist: "A".into(),
            title: "B".into(),
            url: Some("https://soundcloud.com/a/b".into()),
            duration_ms: 1000,
        };
        let now = payload(&l, None);
        assert_eq!(now["listen_type"].as_str(), Some("playing_now"));
        assert!(now["payload"][0].get("listened_at").is_none());
        let done = payload(&l, Some(1_700_000_000));
        assert_eq!(done["listen_type"].as_str(), Some("single"));
        assert_eq!(done["payload"][0]["listened_at"].as_i64(), Some(1_700_000_000));
        let meta = &done["payload"][0]["track_metadata"];
        assert_eq!(meta["artist_name"].as_str(), Some("A"));
        assert_eq!(meta["additional_info"]["duration_ms"].as_u64(), Some(1000));
        assert_eq!(
            meta["additional_info"]["origin_url"].as_str(),
            Some("https://soundcloud.com/a/b")
        );
    }
}
