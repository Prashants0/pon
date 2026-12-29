use std::collections::VecDeque;

struct Cache {
    capacity: usize,
    entries: VecDeque<(u32, u64)>,
    hits: usize,
    misses: usize,
}

impl Cache {
    fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self {
            capacity,
            entries: VecDeque::with_capacity(capacity),
            hits: 0,
            misses: 0,
        }
    }

    fn get(&mut self, key: u32) -> u64 {
        let value = match self.entries.iter().position(|&(k, _)| k == key) {
            Some(index) => {
                self.hits += 1;
                let (_, value) = self.entries.remove(index).unwrap();
                print!("hit  {key:2}");
                value
            }
            None => {
                self.misses += 1;
                print!("miss {key:2}");
                if self.entries.len() == self.capacity {
                    let (old, _) = self.entries.pop_back().unwrap();
                    print!(" (evict {old})");
                }
                fibonacci(key)
            }
        };
        self.entries.push_front((key, value));
        value
    }

    fn keys(&self) -> Vec<u32> {
        self.entries.iter().map(|&(key, _)| key).collect()
    }
}

fn fibonacci(n: u32) -> u64 {
    let (mut a, mut b) = (0, 1);
    for _ in 0..n {
        (a, b) = (b, a + b);
    }
    a
}

fn main() {
    let mut cache = Cache::new(3);
    println!("Fibonacci cache, newest key first");
    for key in [12, 18, 20, 12, 21, 20, 18, 18, 21, 30, 12] {
        let value = cache.get(key);
        println!(" = {value}, keys {:?}", cache.keys());
    }
    println!("{} hits, {} misses", cache.hits, cache.misses);
}
