//! Rust, notes.rs, şarkılara yazılan kısa notlar ("bunu onunla dinlemiştik") — yalnızca bu bilgisayarda, notes.json

use crate::sc::Track;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Notun en uzun hâli, harf
pub const MAX: usize = 280;

#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub track: Track,
    pub text: String,
    /// ne zaman yazıldı, unix sn
    #[serde(default)]
    pub at: i64,
}

/// En yenisi başta
#[derive(Default)]
pub struct Notes {
    list: Vec<Note>,
    at: HashMap<u64, usize>,
}

/// Baştaki ve sondaki boşluklar, üst üste boş satırlar ve fazlası atılır
pub fn tidy(text: &str) -> String {
    let mut out = String::new();
    let mut blank = 0;
    for line in text.trim().lines().map(str::trim_end) {
        blank = if line.trim().is_empty() { blank + 1 } else { 0 };
        if blank < 2 {
            out += line;
            out.push('\n');
        }
    }
    out.trim().chars().take(MAX).collect()
}

impl Notes {
    fn path() -> Option<std::path::PathBuf> {
        crate::session::config_dir().map(|d| d.join("notes.json"))
    }

    pub fn load() -> Self {
        let list = Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self::of(list)
    }

    fn of(list: Vec<Note>) -> Self {
        let mut n = Self {
            list,
            at: HashMap::new(),
        };
        n.index();
        n
    }

    fn index(&mut self) {
        self.at = self
            .list
            .iter()
            .enumerate()
            .map(|(i, n)| (n.track.id, i))
            .collect();
    }

    pub fn save(&self) {
        let (Some(p), Ok(text)) = (Self::path(), serde_json::to_string(&self.list)) else {
            return;
        };
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }

    pub fn list(&self) -> &[Note] {
        &self.list
    }

    pub fn get(&self, id: u64) -> Option<&Note> {
        self.at.get(&id).and_then(|i| self.list.get(*i))
    }

    /// Yaz ya da değiştir; boş metin notu siler
    pub fn set(&mut self, track: &Track, text: &str, now: i64) {
        self.list.retain(|n| n.track.id != track.id);
        let text = tidy(text);
        if !text.is_empty() {
            self.list.insert(
                0,
                Note {
                    track: track.clone(),
                    text,
                    at: now,
                },
            );
        }
        self.index();
    }

    /// Yedekten gelenler: eldekilere dokunmadan eklenir → kaç tane
    pub fn merge(&mut self, more: Vec<Note>) -> usize {
        let n = self.list.len();
        for x in more {
            if self.list.iter().all(|y| y.track.id != x.track.id) {
                self.list.push(x);
            }
        }
        self.index();
        self.list.len() - n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u64) -> Track {
        Track {
            id,
            title: Some(format!("t{id}")),
            ..Track::default()
        }
    }

    #[test]
    fn write_change_delete() {
        let mut n = Notes::default();
        n.set(&track(1), "  sahilde  ", 10);
        n.set(&track(2), "yolda", 20);
        assert_eq!(n.list().iter().map(|x| x.track.id).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(n.get(1).unwrap().text, "sahilde");
        n.set(&track(1), "sahilde, yağmurda", 30);
        assert_eq!((n.list()[0].track.id, n.list().len()), (1, 2));
        n.set(&track(2), "   ", 40);
        assert!(n.get(2).is_none() && n.get(1).is_some());
        let got = n.merge(vec![
            Note {
                track: track(1),
                text: "başka".into(),
                at: 0,
            },
            Note {
                track: track(7),
                text: "yedekten".into(),
                at: 0,
            },
        ]);
        assert_eq!((got, n.get(1).unwrap().text.as_str()), (1, "sahilde, yağmurda"));
        assert_eq!(n.get(7).unwrap().text, "yedekten");
    }

    #[test]
    fn text_is_tidied() {
        assert_eq!(tidy("a  \n\n\n\nb\n"), "a\n\nb");
        assert_eq!(tidy(&"ğ".repeat(900)).chars().count(), MAX);
    }
}
