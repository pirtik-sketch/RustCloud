//! Rust, net.rs, ortak HTTP ayarları — isteğe bağlı vekil sunucu (HTTP ya da SOCKS5) tüm isteklere uygulanır

use std::sync::OnceLock;
use std::time::Duration;

/// SoundCloud dışındaki servislere kendimizi tanıtırız
pub const APP_AGENT: &str = concat!(
    "RustCloud/",
    env!("APP_VERSION"),
    " (https://github.com/pirtik-sketch/RustCloud)"
);

static PROXY: OnceLock<Option<ureq::Proxy>> = OnceLock::new();
static AGENT: OnceLock<ureq::Agent> = OnceLock::new();

/// Açılışta bir kez, ilk istekten önce çağrılır. Adres boşsa doğrudan bağlanılır.
pub fn init(proxy: &str) -> Result<(), String> {
    let p = proxy.trim();
    let parsed = if p.is_empty() {
        None
    } else {
        Some(ureq::Proxy::new(p).map_err(|e| e.to_string())?)
    };
    let _ = PROXY.set(parsed);
    Ok(())
}

pub fn builder() -> ureq::AgentBuilder {
    let b = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20));
    match PROXY.get() {
        Some(Some(p)) => b.proxy(p.clone()),
        _ => b,
    }
}

/// Last.fm, ListenBrainz gibi servisler için ortak istemci
pub fn agent() -> &'static ureq::Agent {
    AGENT.get_or_init(|| builder().user_agent(APP_AGENT).build())
}
