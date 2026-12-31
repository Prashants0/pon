//! Parallel work with scoped threads: a text search over many documents, a parallel merge sort,
//! and a shared cache behind a read-write lock.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex, RwLock};
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Hit {
    document: usize,
    line: usize,
    column: usize,
    text: String,
}

fn make_documents(count: usize) -> Vec<String> {
    let subjects = ["The parser", "A worker", "This module", "Each request", "The cache", "Our scheduler"];
    let verbs = ["rejects", "accepts", "retries", "forwards", "stores", "drops"];
    let objects = ["broken input", "the next job", "stale entries", "every message", "old results", "a timeout error"];
    let mut state = 7u32;
    let mut pick = |n: usize| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 10) as usize % n
    };
    (0..count)
        .map(|d| {
            let lines = 20 + pick(30);
            let mut text = format!("# Document {d}\n");
            for _ in 0..lines {
                text.push_str(&format!("{} {} {}.\n", subjects[pick(6)], verbs[pick(6)], objects[pick(6)]));
            }
            text
        })
        .collect()
}

fn search_document(index: usize, document: &str, needle: &str) -> Vec<Hit> {
    let needle_lower = needle.to_lowercase();
    document
        .lines()
        .enumerate()
        .flat_map(|(line, text)| {
            let lower = text.to_lowercase();
            let columns: Vec<usize> = lower.match_indices(&needle_lower).map(|(at, _)| at).collect();
            columns.into_iter().map(move |column| Hit { document: index, line: line + 1, column: column + 1, text: text.to_string() })
        })
        .collect()
}

/// Splits the documents among `threads` workers that take the next index from a shared counter.
fn parallel_search(documents: &[String], needle: &str, threads: usize) -> (Vec<Hit>, Vec<usize>) {
    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel::<Vec<Hit>>();
    let per_thread = thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let sender = sender.clone();
                let next = &next;
                scope.spawn(move || {
                    let mut handled = 0;
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(document) = documents.get(index) else { break };
                        let hits = search_document(index, document, needle);
                        if !hits.is_empty() {
                            sender.send(hits).unwrap();
                        }
                        handled += 1;
                    }
                    handled
                })
            })
            .collect();
        drop(sender);
        handles.into_iter().map(|h| h.join().unwrap()).collect::<Vec<usize>>()
    });
    let mut hits: Vec<Hit> = receiver.into_iter().flatten().collect();
    hits.sort();
    (hits, per_thread)
}

fn merge<T: Ord + Copy>(left: &[T], right: &[T], out: &mut [T]) {
    let (mut i, mut j) = (0, 0);
    for slot in out.iter_mut() {
        if j == right.len() || (i < left.len() && left[i] <= right[j]) {
            *slot = left[i];
            i += 1;
        } else {
            *slot = right[j];
            j += 1;
        }
    }
}

fn merge_sort<T: Ord + Copy + Send + Sync>(data: &mut [T], depth: u32) {
    if data.len() <= 32 {
        data.sort();
        return;
    }
    let middle = data.len() / 2;
    let (left, right) = data.split_at_mut(middle);
    if depth > 0 {
        thread::scope(|scope| {
            scope.spawn(|| merge_sort(left, depth - 1));
            merge_sort(right, depth - 1);
        });
    } else {
        merge_sort(left, 0);
        merge_sort(right, 0);
    }
    let (left_copy, right_copy) = (left.to_vec(), right.to_vec());
    merge(&left_copy, &right_copy, data);
}

/// Results of an expensive function, shared by all threads.
struct Cache<F> {
    compute: F,
    values: RwLock<HashMap<u64, u64>>,
    hits: AtomicUsize,
    misses: AtomicUsize,
}

impl<F: Fn(u64) -> u64 + Sync> Cache<F> {
    fn new(compute: F) -> Self {
        Cache { compute, values: RwLock::new(HashMap::new()), hits: AtomicUsize::new(0), misses: AtomicUsize::new(0) }
    }

    fn get(&self, key: u64) -> u64 {
        if let Some(&value) = self.values.read().unwrap().get(&key) {
            self.hits.fetch_add(1, Ordering::Relaxed);
            return value;
        }
        let value = (self.compute)(key);
        match self.values.write().unwrap().entry(key) {
            std::collections::hash_map::Entry::Occupied(_) => {}
            std::collections::hash_map::Entry::Vacant(slot) => {
                self.misses.fetch_add(1, Ordering::Relaxed);
                slot.insert(value);
            }
        }
        value
    }
}

fn digit_power_sum(mut n: u64) -> u64 {
    let mut sum = 0;
    while n > 0 {
        sum += (n % 10).pow(5);
        n /= 10;
    }
    sum
}

fn main() {
    let documents = make_documents(120);
    println!("{} documents, {} lines", documents.len(), documents.iter().map(|d| d.lines().count()).sum::<usize>());
    let serial: Vec<Hit> = {
        let mut all: Vec<Hit> = documents.iter().enumerate().flat_map(|(i, d)| search_document(i, d, "TIMEOUT")).collect();
        all.sort();
        all
    };
    for threads in [1, 2, 5, 16] {
        let (hits, per_thread) = parallel_search(&documents, "TIMEOUT", threads);
        assert_eq!(hits, serial);
        println!("{threads:>2} threads: {} hits, documents handled {}", hits.len(), per_thread.iter().sum::<usize>());
    }
    for hit in serial.iter().take(3) {
        println!("  doc {} line {} col {}: {}", hit.document, hit.line, hit.column, hit.text);
    }
    let (twice, _) = parallel_search(&documents, "the", 3);
    let most = twice.iter().fold(HashMap::<usize, usize>::new(), |mut m, h| {
        *m.entry(h.document).or_default() += 1;
        m
    });
    let best = most.iter().map(|(doc, n)| (*n, std::cmp::Reverse(*doc))).max().unwrap();
    println!("\"the\" appears {} times; most often in document {} ({} times)", twice.len(), best.1.0, best.0);
    println!("no hits: {:?}", parallel_search(&documents, "xyzzy", 4).0);

    let mut numbers: Vec<u32> = (0..50_000u32).map(|i| i.wrapping_mul(2654435761) % 100_000).collect();
    let mut expected = numbers.clone();
    expected.sort_unstable();
    merge_sort(&mut numbers, 3);
    println!("merge sort in threads is right: {}; smallest {:?}, largest {:?}", numbers == expected, &numbers[..3], &numbers[numbers.len() - 2..]);
    let mut words: Vec<&str> = "pear apple fig cherry banana grape kiwi lemon mango date".split(' ').collect();
    merge_sort(&mut words, 1);
    println!("{}", words.join(" "));

    let cache = Cache::new(digit_power_sum);
    let found = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for worker in 0..4u64 {
            let (cache, found) = (&cache, &found);
            scope.spawn(move || {
                // Every worker asks for an overlapping range, so most answers come from the cache.
                for n in (10 + worker * 1000..200_000).step_by(1 + worker as usize % 2) {
                    if cache.get(n) == n {
                        found.lock().unwrap().push(n);
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort_unstable();
    found.dedup();
    println!("numbers equal to the sum of the fifth powers of their digits: {found:?} (sum {})", found.iter().sum::<u64>());
    let (hits, misses) = (cache.hits.load(Ordering::Relaxed), cache.misses.load(Ordering::Relaxed));
    println!("cache holds {} values; {} computed once each: {}; hits happened: {}", cache.values.read().unwrap().len(), misses, misses == 199_990, hits > 0);
    let poisoned = Mutex::new(5);
    let outcome = thread::scope(|scope| {
        scope
            .spawn(|| {
                let _guard = poisoned.lock().unwrap();
                let empty: Vec<i32> = Vec::new();
                empty[0]
            })
            .join()
    });
    println!("thread failed: {}, lock poisoned: {}, value still there: {}", outcome.is_err(), poisoned.is_poisoned(), poisoned.into_inner().unwrap_or_else(|e| e.into_inner()));
}
