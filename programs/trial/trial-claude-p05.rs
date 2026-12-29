//! A least-recently-used cache built on a linked list inside a vector.

use std::collections::HashMap;
use std::fmt::Display;
use std::hash::Hash;

struct Entry<K, V> {
    key: K,
    value: V,
    newer: Option<usize>,
    older: Option<usize>,
}

/// All operations take constant time: the map finds the slot of a key, and
/// the slots are linked from the newest to the oldest.
struct LruCache<K, V> {
    capacity: usize,
    slots: Vec<Entry<K, V>>,
    index: HashMap<K, usize>,
    newest: Option<usize>,
    oldest: Option<usize>,
}

impl<K: Clone + Eq + Hash, V> LruCache<K, V> {
    fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "a cache needs room for at least one entry");
        Self {
            capacity,
            slots: Vec::with_capacity(capacity),
            index: HashMap::with_capacity(capacity),
            newest: None,
            oldest: None,
        }
    }

    fn get(&mut self, key: &K) -> Option<&V> {
        let slot = *self.index.get(key)?;
        self.touch(slot);
        Some(&self.slots[slot].value)
    }

    /// Stores a value and returns the entry that had to leave, if any.
    fn insert(&mut self, key: K, value: V) -> Option<(K, V)> {
        if let Some(&slot) = self.index.get(&key) {
            self.slots[slot].value = value;
            self.touch(slot);
            return None;
        }
        let entry = Entry { key: key.clone(), value, newer: None, older: None };
        if self.slots.len() < self.capacity {
            let slot = self.slots.len();
            self.slots.push(entry);
            self.index.insert(key, slot);
            self.link_newest(slot);
            return None;
        }
        let slot = self.oldest.expect("a full cache has an oldest entry");
        self.unlink(slot);
        let evicted = std::mem::replace(&mut self.slots[slot], entry);
        self.index.remove(&evicted.key);
        self.index.insert(key, slot);
        self.link_newest(slot);
        Some((evicted.key, evicted.value))
    }

    fn touch(&mut self, slot: usize) {
        if self.newest != Some(slot) {
            self.unlink(slot);
            self.link_newest(slot);
        }
    }

    fn unlink(&mut self, slot: usize) {
        let Entry { newer, older, .. } = self.slots[slot];
        match newer {
            Some(n) => self.slots[n].older = older,
            None => self.newest = older,
        }
        match older {
            Some(o) => self.slots[o].newer = newer,
            None => self.oldest = newer,
        }
    }

    fn link_newest(&mut self, slot: usize) {
        self.slots[slot].newer = None;
        self.slots[slot].older = self.newest;
        match self.newest {
            Some(n) => self.slots[n].newer = Some(slot),
            None => self.oldest = Some(slot),
        }
        self.newest = Some(slot);
    }

    /// Entries from the newest to the oldest.
    fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        std::iter::successors(self.newest, |&slot| self.slots[slot].older)
            .map(|slot| (&self.slots[slot].key, &self.slots[slot].value))
    }
}

fn describe<K: Clone + Eq + Hash + Display, V: Display>(cache: &LruCache<K, V>) -> String {
    let parts: Vec<String> = cache.iter().map(|(k, v)| format!("{k}={v}")).collect();
    parts.join(" ")
}

/// The slow work that the cache saves: steps of the Collatz sequence.
fn collatz_steps(start: u64) -> u32 {
    let mut n = start;
    let mut steps = 0;
    while n != 1 {
        n = if n.is_multiple_of(2) { n / 2 } else { 3 * n + 1 };
        steps += 1;
    }
    steps
}

fn main() {
    let mut cache = LruCache::new(3);
    let (mut hits, mut misses) = (0, 0);

    for request in [27, 97, 27, 871, 6171, 97, 27, 6171, 6171, 871, 27, 703] {
        let event = if let Some(steps) = cache.get(&request) {
            hits += 1;
            format!("hit   {steps:>3} steps")
        } else {
            misses += 1;
            let steps = collatz_steps(request);
            match cache.insert(request, steps) {
                Some((old, _)) => format!("miss  {steps:>3} steps, drops {old}"),
                None => format!("miss  {steps:>3} steps"),
            }
        };
        println!("{request:>5}: {event:<28} [{}]", describe(&cache));
    }

    cache.insert(27, 0);
    println!("After overwriting 27: [{}]", describe(&cache));

    let rate = 100.0 * f64::from(hits) / f64::from(hits + misses);
    println!("{hits} hits, {misses} misses, hit rate {rate:.1}%");
}
