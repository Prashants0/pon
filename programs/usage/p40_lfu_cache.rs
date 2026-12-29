use std::collections::{BTreeMap, HashMap, VecDeque};

struct Entry {
    val: i32,
    freq: usize,
}

struct LfuCache {
    cap: usize,
    entries: HashMap<String, Entry>,
    buckets: BTreeMap<usize, VecDeque<String>>,
    evictions: usize,
}

impl LfuCache {
    fn new(cap: usize) -> Self {
        Self {
            cap,
            entries: HashMap::new(),
            buckets: BTreeMap::new(),
            evictions: 0,
        }
    }

    fn touch(&mut self, key: &str) {
        let old_freq = self.entries[key].freq;
        let new_freq = old_freq + 1;
        self.entries.get_mut(key).unwrap().freq = new_freq;

        if let Some(q) = self.buckets.get_mut(&old_freq) {
            if let Some(pos) = q.iter().position(|k| k == key) {
                q.remove(pos);
            }
            if q.is_empty() {
                self.buckets.remove(&old_freq);
            }
        }
        self.buckets.entry(new_freq).or_default().push_back(key.to_string());
    }

    fn get(&mut self, key: &str) -> Option<i32> {
        if !self.entries.contains_key(key) {
            return None;
        }
        self.touch(key);
        Some(self.entries[key].val)
    }

    fn put(&mut self, key: &str, val: i32) {
        if self.cap == 0 {
            return;
        }
        if let Some(e) = self.entries.get_mut(key) {
            e.val = val;
            self.touch(key);
            return;
        }
        if self.entries.len() == self.cap {
            let (&min_freq, _) = self.buckets.first_key_value().unwrap();
            let q = self.buckets.get_mut(&min_freq).unwrap();
            let victim = q.pop_front().unwrap();
            if q.is_empty() {
                self.buckets.remove(&min_freq);
            }
            self.entries.remove(&victim);
            self.evictions += 1;
        }
        self.entries.insert(key.to_string(), Entry { val, freq: 1 });
        self.buckets.entry(1).or_default().push_back(key.to_string());
    }
}

fn main() {
    let mut cache = LfuCache::new(3);
    cache.put("k1", 10);
    cache.put("k2", 20);
    cache.put("k3", 30);
    println!("get k1: {:?}", cache.get("k1"));
    println!("get k1: {:?}", cache.get("k1"));
    println!("get k2: {:?}", cache.get("k2"));
    cache.put("k4", 40); // evicts k3 (freq 1)
    println!("get k3: {:?}", cache.get("k3"));
    cache.put("k5", 50); // evicts k4 (freq 1)
    println!("get k4: {:?}", cache.get("k4"));
    println!("get k2: {:?}", cache.get("k2"));

    let mut summary: Vec<(String, i32, usize)> = cache
        .entries
        .iter()
        .map(|(k, e)| (k.clone(), e.val, e.freq))
        .collect();
    summary.sort();
    println!("remaining={summary:?} evictions={}", cache.evictions);
}
