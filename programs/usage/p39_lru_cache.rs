use std::collections::HashMap;
use std::hash::Hash;

struct Node<K, V> {
    key: K,
    val: V,
    prev: Option<usize>,
    next: Option<usize>,
}

struct LruCache<K, V> {
    cap: usize,
    map: HashMap<K, usize>,
    nodes: Vec<Option<Node<K, V>>>,
    free: Vec<usize>,
    head: Option<usize>,
    tail: Option<usize>,
    hits: usize,
    misses: usize,
    evictions: usize,
}

impl<K: Eq + Hash + Clone, V> LruCache<K, V> {
    fn new(cap: usize) -> Self {
        assert!(cap > 0);
        Self {
            cap,
            map: HashMap::new(),
            nodes: Vec::new(),
            free: Vec::new(),
            head: None,
            tail: None,
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    fn detach(&mut self, idx: usize) {
        let (prev, next) = {
            let n = self.nodes[idx].as_ref().unwrap();
            (n.prev, n.next)
        };
        match prev {
            Some(p) => self.nodes[p].as_mut().unwrap().next = next,
            None => self.head = next,
        }
        match next {
            Some(nx) => self.nodes[nx].as_mut().unwrap().prev = prev,
            None => self.tail = prev,
        }
        let n = self.nodes[idx].as_mut().unwrap();
        n.prev = None;
        n.next = None;
    }

    fn push_front(&mut self, idx: usize) {
        let old_head = self.head;
        {
            let n = self.nodes[idx].as_mut().unwrap();
            n.prev = None;
            n.next = old_head;
        }
        match old_head {
            Some(h) => self.nodes[h].as_mut().unwrap().prev = Some(idx),
            None => self.tail = Some(idx),
        }
        self.head = Some(idx);
    }

    fn get(&mut self, key: &K) -> Option<&V> {
        if let Some(&idx) = self.map.get(key) {
            self.hits += 1;
            self.detach(idx);
            self.push_front(idx);
            Some(&self.nodes[idx].as_ref().unwrap().val)
        } else {
            self.misses += 1;
            None
        }
    }

    fn put(&mut self, key: K, val: V) {
        if let Some(&idx) = self.map.get(&key) {
            self.nodes[idx].as_mut().unwrap().val = val;
            self.detach(idx);
            self.push_front(idx);
            return;
        }
        if self.map.len() == self.cap {
            let victim = self.tail.unwrap();
            self.detach(victim);
            let old = self.nodes[victim].take().unwrap();
            self.map.remove(&old.key);
            self.free.push(victim);
            self.evictions += 1;
        }
        let node = Node { key: key.clone(), val, prev: None, next: None };
        let idx = if let Some(slot) = self.free.pop() {
            self.nodes[slot] = Some(node);
            slot
        } else {
            self.nodes.push(Some(node));
            self.nodes.len() - 1
        };
        self.push_front(idx);
        self.map.insert(key, idx);
    }

    fn order_keys(&self) -> Vec<K> {
        let mut out = Vec::new();
        let mut cur = self.head;
        while let Some(idx) = cur {
            let n = self.nodes[idx].as_ref().unwrap();
            out.push(n.key.clone());
            cur = n.next;
        }
        out
    }
}

fn main() {
    let mut cache = LruCache::new(3);
    cache.put("a", 1);
    cache.put("b", 2);
    cache.put("c", 3);
    println!("get a = {:?}", cache.get(&"a"));
    cache.put("d", 4); // evicts b
    println!("get b = {:?}", cache.get(&"b"));
    cache.put("c", 30);
    cache.put("e", 5); // evicts a
    println!("order = {:?}", cache.order_keys());
    println!("hits={} misses={} evictions={}", cache.hits, cache.misses, cache.evictions);
}
