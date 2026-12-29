use std::collections::VecDeque;

struct LruCache<K, V> {
    capacity: usize,
    entries: VecDeque<(K, V)>,
    hits: usize,
    misses: usize,
}

impl<K: PartialEq, V> LruCache<K, V> {
    fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "cache capacity must be positive");
        Self {
            capacity,
            entries: VecDeque::with_capacity(capacity),
            hits: 0,
            misses: 0,
        }
    }

    fn get(&mut self, key: &K) -> Option<&V> {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == key) {
            self.hits += 1;
            let entry = self.entries.remove(pos).expect("valid index");
            self.entries.push_front(entry);
            self.entries.front().map(|(_, v)| v)
        } else {
            self.misses += 1;
            None
        }
    }

    fn put(&mut self, key: K, value: V) -> Option<(K, V)> {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
            self.entries.push_front((key, value));
            return None;
        }
        let evicted = if self.entries.len() == self.capacity {
            self.entries.pop_back()
        } else {
            None
        };
        self.entries.push_front((key, value));
        evicted
    }

    fn keys_mru_to_lru(&self) -> Vec<&K> {
        self.entries.iter().map(|(k, _)| k).collect()
    }
}

enum Op {
    Put(&'static str, &'static str),
    Get(&'static str),
}

fn main() {
    let mut cache = LruCache::new(3);
    let script = [
        Op::Put("user:1", "Ada"),
        Op::Put("user:2", "Grace"),
        Op::Put("user:3", "Linus"),
        Op::Get("user:1"),
        Op::Put("user:4", "Ken"),
        Op::Get("user:2"),
        Op::Get("user:3"),
        Op::Put("user:5", "Barbara"),
        Op::Put("user:3", "Linus T."),
        Op::Get("user:3"),
        Op::Get("user:4"),
        Op::Get("user:1"),
    ];

    println!("LRU Cache Trace (capacity = {})", cache.capacity);
    println!("{}", "-".repeat(64));

    for (step, op) in script.iter().enumerate() {
        match *op {
            Op::Put(k, v) => {
                let evicted = cache.put(k, v);
                match evicted {
                    Some((ek, _)) => println!("{:>2}. PUT {k} = {v:<8} | EVICT {ek} | order {:?}", step + 1, cache.keys_mru_to_lru()),
                    None => println!("{:>2}. PUT {k} = {v:<8} | stored     | order {:?}", step + 1, cache.keys_mru_to_lru()),
                }
            }
            Op::Get(k) => match cache.get(&k).copied() {
                Some(v) => println!("{:>2}. GET {k:<17} | HIT  ({v}) | order {:?}", step + 1, cache.keys_mru_to_lru()),
                None => println!("{:>2}. GET {k:<17} | MISS       | order {:?}", step + 1, cache.keys_mru_to_lru()),
            },
        }
    }

    let total = cache.hits + cache.misses;
    let rate = 100.0 * cache.hits as f64 / total as f64;
    println!("{}", "-".repeat(64));
    println!(
        "Summary: {} hits, {} misses ({:.1}% hit rate), final MRU->LRU: {:?}",
        cache.hits,
        cache.misses,
        rate,
        cache.keys_mru_to_lru(),
    );
}
