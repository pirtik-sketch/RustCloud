//! Rust, i18n.rs, Türkçe/İngilizce arayüz — sistem diline göre otomatik, ayarlardan değiştirilebilir

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LangPref {
    System,
    Turkish,
    English,
}

impl LangPref {
    pub fn key(self) -> &'static str {
        match self {
            LangPref::System => "system",
            LangPref::Turkish => "tr",
            LangPref::English => "en",
        }
    }

    pub fn from_key(k: &str) -> Self {
        match k {
            "tr" => LangPref::Turkish,
            "en" => LangPref::English,
            _ => LangPref::System,
        }
    }
}

/// Sistem dili Türkçe ise Türkçe, değilse İngilizce.
pub fn system_is_turkish() -> bool {
    sys_locale::get_locale()
        .map(|l| l.to_ascii_lowercase().starts_with("tr"))
        .unwrap_or(false)
}

pub fn apply(pref: LangPref) {
    let english = match pref {
        LangPref::System => !system_is_turkish(),
        LangPref::Turkish => false,
        LangPref::English => true,
    };
    ENGLISH.store(english, Ordering::Relaxed);
}

pub fn en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// `t!("Türkçe", "English")` → o anki dile göre &'static str
macro_rules! t {
    ($tr:literal, $en:literal) => {
        if $crate::i18n::en() {
            $en
        } else {
            $tr
        }
    };
}

/// `tf!("{} parça", "{} tracks", n)` → o anki dile göre format!
macro_rules! tf {
    ($tr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::en() {
            format!($en $(, $arg)*)
        } else {
            format!($tr $(, $arg)*)
        }
    };
}
