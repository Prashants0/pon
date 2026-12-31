// A cache that forgets what was used longest ago: a generic map with a linked list kept in a vector.
use std::borrow::Borrow;
use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

const NONE: usize = usize::MAX;

struct Slot<K, V> {
    key: K,
    value: V,
    prev: usize,
    next: usize,
}

pub struct Lru<K, V> {
    capacity: usize,
    slots: Vec<Slot<K, V>>,
    index: HashMap<K, usize>,
    head: usize,
    tail: usize,
    hits: u64,
    misses: u64,
}

pub struct Iter<'a, K, V> {
    cache: &'a Lru<K, V>,
    at: usize,
    left: usize,
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);
    fn next(&mut self) -> Option<Self::Item> {
        let slot = self.cache.slots.get(self.at)?;
        self.at = slot.next;
        self.left -= 1;
        Some((&slot.key, &slot.value))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl<K, V> ExactSizeIterator for Iter<'_, K, V> {}

impl<K: Hash + Eq + Clone, V> Lru<K, V> {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "a cache needs room for one entry");
        Lru { capacity, slots: Vec::with_capacity(capacity), index: HashMap::new(), head: NONE, tail: NONE, hits: 0, misses: 0 }
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    fn unlink(&mut self, i: usize) {
        let (prev, next) = (self.slots[i].prev, self.slots[i].next);
        match prev {
            NONE => self.head = next,
            p => self.slots[p].next = next,
        }
        match next {
            NONE => self.tail = prev,
            n => self.slots[n].prev = prev,
        }
    }

    fn push_front(&mut self, i: usize) {
        self.slots[i].prev = NONE;
        self.slots[i].next = self.head;
        if self.head != NONE {
            self.slots[self.head].prev = i;
        }
        self.head = i;
        if self.tail == NONE {
            self.tail = i;
        }
    }

    fn touch(&mut self, i: usize) {
        if self.head != i {
            self.unlink(i);
            self.push_front(i);
        }
    }

    pub fn get<Q>(&mut self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        match self.index.get(key).copied() {
            Some(i) => {
                self.hits += 1;
                self.touch(i);
                Some(&self.slots[i].value)
            }
            None => {
                self.misses += 1;
                None
            }
        }
    }

    pub fn peek<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.index.get(key).map(|&i| &self.slots[i].value)
    }

    /// Returns what had to go: the old value of the key, or the entry that was used longest ago.
    pub fn put(&mut self, key: K, value: V) -> Option<(K, V)> {
        if let Some(&i) = self.index.get(&key) {
            let old = std::mem::replace(&mut self.slots[i].value, value);
            self.touch(i);
            return Some((key, old));
        }
        if self.slots.len() < self.capacity {
            self.slots.push(Slot { key: key.clone(), value, prev: NONE, next: NONE });
            let i = self.slots.len() - 1;
            self.index.insert(key, i);
            self.push_front(i);
            return None;
        }
        let i = self.tail;
        self.unlink(i);
        let old = std::mem::replace(&mut self.slots[i], Slot { key: key.clone(), value, prev: NONE, next: NONE });
        self.index.remove(&old.key);
        self.index.insert(key, i);
        self.push_front(i);
        Some((old.key, old.value))
    }

    pub fn get_or_insert_with(&mut self, key: K, make: impl FnOnce(&K) -> V) -> &V {
        if self.get(&key).is_none() {
            let value = make(&key);
            self.put(key.clone(), value);
        }
        let i = self.index[&key];
        &self.slots[i].value
    }

    pub fn iter(&self) -> Iter<'_, K, V> {
        Iter { cache: self, at: self.head, left: self.slots.len() }
    }

    pub fn hit_rate(&self) -> f64 {
        let total = self.hits + self.misses;
        if total == 0 { 0.0 } else { self.hits as f64 / total as f64 }
    }
}

impl<'a, K: Hash + Eq + Clone, V> IntoIterator for &'a Lru<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;
    fn into_iter(self) -> Iter<'a, K, V> {
        self.iter()
    }
}

fn order<K: Debug + Hash + Eq + Clone, V>(cache: &Lru<K, V>) -> String {
    cache.iter().map(|(k, _)| format!("{k:?}")).collect::<Vec<_>>().join(" ")
}

fn slow_square(calls: &mut u32, n: u64) -> u64 {
    *calls += 1;
    n * n
}

fn main() {
    let mut cache: Lru<String, u32> = Lru::new(3);
    for (word, n) in [("one", 1), ("two", 2), ("three", 3)] {
        assert!(cache.put(word.to_string(), n).is_none());
    }
    println!("order: {}", order(&cache));
    let two = cache.get("two").copied();
    println!("get two: {two:?}; order: {}", order(&cache));
    println!("put four pushes out {:?}; order: {}", cache.put("four".into(), 4), order(&cache));
    let one = cache.get("one").copied();
    println!("get one: {one:?}, peek three: {:?}, order: {}", cache.peek("three"), order(&cache));
    println!("put two again gives {:?}; order: {}", cache.put("two".into(), 22), order(&cache));
    println!("put five pushes out {:?}; order: {}", cache.put("five".into(), 5), order(&cache));
    println!("len {}, hit rate {:.2}", cache.len(), cache.hit_rate());
    let total: u32 = (&cache).into_iter().map(|(_, v)| v).sum();
    println!("sum {total}, exact size {}", cache.iter().len());

    let mut calls = 0;
    let mut squares: Lru<u64, u64> = Lru::new(4);
    let requests = [3, 7, 3, 3, 9, 11, 7, 2, 3, 2, 9, 9, 100, 3];
    let mut sum = 0;
    for n in requests {
        sum += *squares.get_or_insert_with(n, |&k| slow_square(&mut calls, k));
    }
    println!("sum of squares {sum}; computed {calls} of {} requests; hit rate {:.3}", requests.len(), squares.hit_rate());
    println!("kept: {:?}", squares.iter().collect::<Vec<_>>());

    let mut single: Lru<&str, Vec<u8>> = Lru::new(1);
    single.put("a", vec![1]);
    let gone = single.put("b", vec![2, 3]);
    let b_len = single.get("b").map(Vec::len);
    println!("{gone:?} {:?} {b_len:?} {}", single.peek("a"), order(&single));
    let mut pairs: Lru<(u8, u8), char> = Lru::new(2);
    for (i, c) in "abcabca".chars().enumerate() {
        let key = (i as u8 % 3, 0);
        if let Some((k, old)) = pairs.put(key, c) {
            print!("{k:?}{old} ");
        }
    }
    println!("| {}", order(&pairs));
}
