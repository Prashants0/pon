//! A least-recently-used cache: a hash map into a doubly linked list kept in a vector.
use std::borrow::Borrow;
use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

#[derive(Debug)]
struct Node<K, V> { key: K, value: V, prev: Option<usize>, next: Option<usize> }

pub struct LruCache<K, V> {
    map: HashMap<K, usize>,
    nodes: Vec<Node<K, V>>,
    head: Option<usize>,
    tail: Option<usize>,
    capacity: usize,
    hits: u64,
    misses: u64,
}

impl<K, V> LruCache<K, V>
where
    K: Hash + Eq + Clone,
{
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "capacity must be positive");
        LruCache { map: HashMap::with_capacity(capacity), nodes: Vec::with_capacity(capacity), head: None, tail: None, capacity, hits: 0, misses: 0 }
    }

    fn detach(&mut self, i: usize) {
        let (prev, next) = (self.nodes[i].prev.take(), self.nodes[i].next.take());
        match prev { Some(p) => self.nodes[p].next = next, None => self.head = next }
        match next { Some(n) => self.nodes[n].prev = prev, None => self.tail = prev }
    }

    fn push_front(&mut self, i: usize) {
        self.nodes[i].next = self.head;
        if let Some(h) = self.head.replace(i) { self.nodes[h].prev = Some(i); }
        self.tail.get_or_insert(i);
    }

    pub fn get<Q>(&mut self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let Some(&i) = self.map.get(key) else {
            self.misses += 1;
            return None;
        };
        self.hits += 1;
        self.detach(i);
        self.push_front(i);
        Some(&self.nodes[i].value)
    }

    pub fn put(&mut self, key: K, value: V) -> Option<(K, V)> {
        if let Some(&i) = self.map.get(&key) {
            let old = std::mem::replace(&mut self.nodes[i].value, value);
            self.detach(i);
            self.push_front(i);
            return Some((key, old));
        }
        let mut evicted = None;
        let i = if self.nodes.len() == self.capacity {
            let i = self.tail.expect("a full cache has a tail");
            self.detach(i);
            let node = Node { key: key.clone(), value, prev: None, next: None };
            let old = std::mem::replace(&mut self.nodes[i], node);
            self.map.remove(&old.key);
            evicted = Some((old.key, old.value));
            i
        } else {
            self.nodes.push(Node { key: key.clone(), value, prev: None, next: None });
            self.nodes.len() - 1
        };
        self.map.insert(key, i);
        self.push_front(i);
        evicted
    }

    pub fn iter(&self) -> Iter<'_, K, V> { Iter { cache: self, at: self.head } }
    pub fn hit_rate(&self) -> f64 {
        let all = self.hits + self.misses;
        if all == 0 { 0.0 } else { self.hits as f64 / all as f64 }
    }
}

pub struct Iter<'a, K, V> { cache: &'a LruCache<K, V>, at: Option<usize> }
impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);
    fn next(&mut self) -> Option<Self::Item> {
        let node = &self.cache.nodes[self.at?];
        self.at = node.next;
        Some((&node.key, &node.value))
    }
}
impl<'a, K: Hash + Eq + Clone, V> IntoIterator for &'a LruCache<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter { self.iter() }
}

fn show<K: Debug + Hash + Eq + Clone, V: Debug>(cache: &LruCache<K, V>) {
    let parts: Vec<String> = cache.iter().map(|(k, v)| format!("{k:?}={v:?}")).collect();
    println!("[{}]", parts.join(", "));
}

fn slow_square(cache: &mut LruCache<u64, u64>, n: u64, calls: &mut usize) -> u64 {
    if let Some(v) = cache.get(&n) { return *v; }
    *calls += 1;
    let v = n * n;
    cache.put(n, v);
    v
}

fn main() {
    let mut cache: LruCache<String, usize> = LruCache::new(3);
    for word in "one two three two four one".split(' ') {
        let evicted = cache.put(word.to_string(), word.len());
        print!("put {word:<5} evicted {evicted:?} ");
        show(&cache);
    }
    println!("{:?}", cache.get("two"));
    println!("{:?}", cache.get("three"));
    show(&cache);
    let total: usize = (&cache).into_iter().map(|(_, v)| v).sum();
    for (k, v) in &cache { print!("{k}:{v} "); }
    println!("total {total}");
    let mut squares = LruCache::new(8);
    let mut calls = 0;
    let sum: u64 = [1, 2, 3, 1, 2, 9, 9, 10, 11, 12, 13, 14, 1].iter().map(|&n| slow_square(&mut squares, n, &mut calls)).sum();
    println!("sum {sum}, {calls} computed, hit rate {:.2}", squares.hit_rate());
}
