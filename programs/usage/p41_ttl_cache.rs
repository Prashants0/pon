use std::collections::BTreeMap;

struct TtlEntry<V> {
    value: V,
    expires_at: u64,
    inserted_at: u64,
}

struct TtlCache<V> {
    now: u64,
    max_entries: usize,
    items: BTreeMap<String, TtlEntry<V>>,
    expired_evictions: usize,
    cap_evictions: usize,
    computations: usize,
}

impl<V: Clone> TtlCache<V> {
    fn new(max_entries: usize) -> Self {
        Self {
            now: 0,
            max_entries,
            items: BTreeMap::new(),
            expired_evictions: 0,
            cap_evictions: 0,
            computations: 0,
        }
    }

    fn advance(&mut self, delta: u64) {
        self.now += delta;
    }

    fn sweep(&mut self) {
        let now = self.now;
        let before = self.items.len();
        self.items.retain(|_, e| e.expires_at > now);
        self.expired_evictions += before - self.items.len();
    }

    fn insert(&mut self, key: &str, value: V, ttl: u64) {
        self.sweep();
        if !self.items.contains_key(key) && self.items.len() >= self.max_entries {
            if let Some(oldest) = self
                .items
                .iter()
                .min_by_key(|(k, e)| (e.inserted_at, *k))
                .map(|(k, _)| k.clone())
            {
                self.items.remove(&oldest);
                self.cap_evictions += 1;
            }
        }
        self.items.insert(
            key.to_string(),
            TtlEntry {
                value,
                expires_at: self.now + ttl,
                inserted_at: self.now,
            },
        );
    }

    fn get(&mut self, key: &str) -> Option<V> {
        let expired = self.items.get(key).is_some_and(|e| e.expires_at <= self.now);
        if expired {
            self.items.remove(key);
            self.expired_evictions += 1;
            return None;
        }
        self.items.get(key).map(|e| e.value.clone())
    }

    fn get_or_insert_with<F: FnOnce() -> V>(&mut self, key: &str, ttl: u64, f: F) -> V {
        if let Some(v) = self.get(key) {
            return v;
        }
        self.computations += 1;
        let v = f();
        self.insert(key, v.clone(), ttl);
        v
    }
}

fn main() {
    let mut cache: TtlCache<String> = TtlCache::new(3);
    cache.insert("session:1", "alice".into(), 100);
    cache.advance(20);
    cache.insert("session:2", "bob".into(), 50);
    cache.advance(20);
    cache.insert("session:3", "carol".into(), 80);
    cache.advance(10);
    println!("s1={:?} s2={:?}", cache.get("session:1"), cache.get("session:2"));

    cache.advance(25); // t=75 -> session:2 expired (70)
    println!("s2 after expiry={:?}", cache.get("session:2"));

    let v = cache.get_or_insert_with("session:4", 60, || "dave".into());
    println!("computed s4={v}");
    let v2 = cache.get_or_insert_with("session:4", 60, || "unreachable".into());
    println!("cached s4={v2}");

    cache.advance(10); // t=85
    cache.insert("session:5", "eve".into(), 100); // cap eviction of session:1

    let keys: Vec<&String> = cache.items.keys().collect();
    println!(
        "keys={keys:?} expired={} cap_evict={} computed={}",
        cache.expired_evictions, cache.cap_evictions, cache.computations
    );
}
