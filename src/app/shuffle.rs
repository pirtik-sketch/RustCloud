//! Rust, app/shuffle.rs, karıştırma — sıranın kendisi karışır, böylece "Sıradaki" listesi hep gerçeği gösterir;
//! kapatınca eski sıra geri gelir. "Akıllı" modda her birkaç parçada bir çalana benzer bir parça araya girer.

use super::{App, Msg};
use crate::sc::Track;
use crate::util;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Akıllı karıştırmada bu kadar parçada bir öneri girer
const EVERY: usize = 3;

/// Karışık sırayı `order`daki düzene döndürür; sonradan eklenenler çalan parçanın hemen ardında kalır.
/// Çalan parçanın yeni indeksiyle birlikte döner.
fn restore(queue: Vec<Track>, order: &[u64], cur: usize) -> (Vec<Track>, usize) {
    let rank: HashMap<u64, usize> = order
        .iter()
        .rev()
        .enumerate()
        .map(|(i, id)| (*id, order.len() - 1 - i))
        .collect();
    let cur_id = queue.get(cur).map(|t| t.id);
    let (mut known, extra): (Vec<Track>, Vec<Track>) =
        queue.into_iter().partition(|t| rank.contains_key(&t.id));
    known.sort_by_key(|t| rank[&t.id]);
    let at = known
        .iter()
        .position(|t| Some(t.id) == cur_id)
        .map_or(known.len(), |i| i + 1);
    known.splice(at..at, extra);
    let cur = known.iter().position(|t| Some(t.id) == cur_id).unwrap_or(0);
    (known, cur)
}

/// `at`tan sonra her EVERY parçada bir `extra`dan sıradakini araya koyar
fn weave(mut queue: Vec<Track>, at: usize, extra: Vec<Track>) -> Vec<Track> {
    let mut i = at + EVERY;
    for t in extra {
        if i > queue.len() {
            break;
        }
        queue.insert(i, t);
        i += EVERY + 1;
    }
    queue
}

impl App {
    /// Yeni sıra kur → çalınacak indeks. Karıştırma açıksa seçilen başa geçer, kalanı karışır.
    pub(super) fn set_queue(&mut self, tracks: Vec<Track>, i: usize) -> usize {
        self.unshuffled = None;
        self.mixed_in.clear();
        let mut tracks = tracks;
        let mut i = i;
        self.swap_in(&mut tracks);
        if self.settings.hide_explicit {
            let keep = tracks.get(i).map(|t| t.id);
            tracks.retain(|t| Some(t.id) == keep || !t.is_explicit());
            i = tracks.iter().position(|t| Some(t.id) == keep).unwrap_or(0);
        }
        if self.shuffle && tracks.len() > 1 {
            self.unshuffled = Some(tracks.iter().map(|t| t.id).collect());
            let first = tracks.remove(i);
            util::shuffle(&mut tracks, &mut self.rng);
            tracks.insert(0, first);
            i = 0;
        }
        self.queue = Arc::new(tracks);
        i
    }

    pub(super) fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        self.save_settings();
        let Some(c) = self.cur else { return };
        if on {
            self.unshuffled = Some(self.queue.iter().map(|t| t.id).collect());
            let q = Arc::make_mut(&mut self.queue);
            if c + 1 < q.len() {
                util::shuffle(&mut q[c + 1..], &mut self.rng);
            }
            self.request_smart();
        } else {
            self.drop_mixed();
            if let Some(order) = self.unshuffled.take() {
                let q = std::mem::take(Arc::make_mut(&mut self.queue));
                let (q, cur) = restore(q, &order, self.cur.unwrap_or(0));
                self.queue = Arc::new(q);
                self.cur = Some(cur);
            }
        }
    }

    pub(super) fn set_smart_shuffle(&mut self, on: bool) {
        self.settings.smart_shuffle = on;
        self.save_settings();
        if on {
            if self.shuffle {
                self.request_smart();
            } else {
                self.set_shuffle(true);
            }
        } else {
            self.drop_mixed();
        }
    }

    /// Henüz çalmamış önerileri sıradan çıkar
    fn drop_mixed(&mut self) {
        let Some(c) = self.cur else { return };
        if self.mixed_in.is_empty() {
            return;
        }
        let mixed = std::mem::take(&mut self.mixed_in);
        let q = Arc::make_mut(&mut self.queue);
        let mut i = 0;
        q.retain(|t| {
            let keep = i <= c || !mixed.contains(&t.id);
            i += 1;
            keep
        });
    }

    /// Akıllı karıştırma açıksa çalana benzer parçaları iste
    pub(super) fn request_smart(&mut self) {
        if !self.settings.smart_shuffle || !self.shuffle {
            return;
        }
        let Some(seed) = self.current_id() else { return };
        let sc = self.sc.clone();
        self.spawn(move || Msg::Smart {
            seed,
            res: sc.related(seed),
        });
    }

    pub(super) fn mix_in(&mut self, seed: u64, list: Vec<Track>) {
        // bu arada karıştırma kapandıysa ya da başka sıra başladıysa bırak
        if !self.shuffle || !self.settings.smart_shuffle || !self.queue.iter().any(|t| t.id == seed) {
            return;
        }
        let Some(c) = self.cur else { return };
        let have: HashSet<u64> = self.queue.iter().map(|t| t.id).collect();
        let fresh: Vec<Track> = self
            .wanted(list)
            .into_iter()
            .filter(|t| t.is_playable() && !have.contains(&t.id))
            .collect();
        let n = self.queue.len();
        self.mixed_in.extend(fresh.iter().map(|t| t.id));
        let q = std::mem::take(Arc::make_mut(&mut self.queue));
        self.queue = Arc::new(weave(q, c, fresh));
        let added = self.queue.len() - n;
        if added > 0 {
            self.notify(
                tf!(
                    "Akıllı karıştırma: araya {} benzer parça girdi",
                    "Smart shuffle: {} similar tracks mixed in",
                    added
                ),
                false,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(ids: &[u64]) -> Vec<Track> {
        ids.iter()
            .map(|i| serde_json::from_str(&format!(r#"{{"id":{i},"title":"t"}}"#)).unwrap())
            .collect()
    }
    fn ids(v: &[Track]) -> Vec<u64> {
        v.iter().map(|t| t.id).collect()
    }

    #[test]
    fn restoring_puts_the_list_back() {
        // 1..5 karışmış, 3 çalıyor; 9 sonradan "sıradaki" yapılmış
        let (v, cur) = restore(q(&[4, 3, 9, 1, 5, 2]), &[1, 2, 3, 4, 5], 1);
        assert_eq!(ids(&v), vec![1, 2, 3, 9, 4, 5]);
        assert_eq!(v[cur].id, 3);
        // çalan parça eski sırada yoksa kaybolmaz
        let (v, cur) = restore(q(&[7, 2, 1]), &[1, 2], 0);
        assert_eq!(ids(&v), vec![1, 2, 7]);
        assert_eq!(v[cur].id, 7);
        assert_eq!(restore(vec![], &[1], 0).1, 0);
    }

    #[test]
    fn suggestions_are_spread_out() {
        let v = weave(q(&[1, 2, 3, 4, 5, 6, 7]), 0, q(&[101, 102, 103]));
        assert_eq!(ids(&v), vec![1, 2, 3, 101, 4, 5, 6, 102, 7]);
        // kısa sırada taşmaz
        assert_eq!(ids(&weave(q(&[1]), 0, q(&[101]))), vec![1]);
    }
}
