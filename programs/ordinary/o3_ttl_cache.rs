//! A cache that evicts the least frequently used entry and lets entries expire,
//! generic over key, value and the clock; plus a memoizing wrapper for functions.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Debug;
use std::hash::Hash;
use std::rc::Rc;

pub trait Clock {
    fn now(&self) -> u64;
}

/// A clock that the test moves by hand.
#[derive(Clone, Default)]
pub struct ManualClock(Rc<Cell<u64>>);

impl ManualClock {
    pub fn advance(&self, by: u64) {
        self.0.set(self.0.get() + by);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> u64 {
        self.0.get()
    }
}

impl<F: Fn() -> u64> Clock for F {
    fn now(&self) -> u64 {
        self()
    }
}

struct Slot<V> {
    value: V,
    uses: u64,
    last_used: u64,
    expires: Option<u64>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counters {
    pub hits: u64,
    pub misses: u64,
    pub evicted: u64,
    pub expired: u64,
}

pub struct LfuCache<K, V, C = ManualClock> {
    slots: HashMap<K, Slot<V>>,
    /// (uses, last_used, key): the first element is the next to be evicted.
    order: BTreeSet<(u64, u64, K)>,
    capacity: usize,
    default_ttl: Option<u64>,
    clock: C,
    tick: u64,
    counters: Counters,
}

impl<K, V, C> LfuCache<K, V, C>
where
    K: Hash + Eq + Ord + Clone,
    C: Clock,
{
    pub fn with_clock(capacity: usize, clock: C) -> Self {
        LfuCache { slots: HashMap::new(), order: BTreeSet::new(), capacity, default_ttl: None, clock, tick: 0, counters: Counters::default() }
    }

    pub fn ttl(mut self, ttl: u64) -> Self {
        self.default_ttl = Some(ttl);
        self
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    fn remove_entry(&mut self, key: &K) -> Option<V> {
        let slot = self.slots.remove(key)?;
        self.order.remove(&(slot.uses, slot.last_used, key.clone()));
        Some(slot.value)
    }

    fn is_expired(&self, key: &K) -> bool {
        self.slots.get(key).is_some_and(|s| s.expires.is_some_and(|at| at <= self.clock.now()))
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        if self.is_expired(key) {
            self.remove_entry(key);
            self.counters.expired += 1;
        }
        self.tick += 1;
        let tick = self.tick;
        match self.slots.get_mut(key) {
            Some(slot) => {
                self.order.remove(&(slot.uses, slot.last_used, key.clone()));
                slot.uses += 1;
                slot.last_used = tick;
                self.order.insert((slot.uses, slot.last_used, key.clone()));
                self.counters.hits += 1;
                Some(&slot.value)
            }
            None => {
                self.counters.misses += 1;
                None
            }
        }
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<K> {
        self.insert_with_ttl(key, value, self.default_ttl)
    }

    /// Returns the key that had to leave, if any.
    pub fn insert_with_ttl(&mut self, key: K, value: V, ttl: Option<u64>) -> Option<K> {
        self.tick += 1;
        let expires = ttl.map(|t| self.clock.now() + t);
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.value = value;
            slot.expires = expires;
            return None;
        }
        let mut evicted = None;
        if self.slots.len() >= self.capacity {
            self.purge_expired();
            if self.slots.len() >= self.capacity {
                let (_, _, victim) = self.order.pop_first()?;
                self.slots.remove(&victim);
                self.counters.evicted += 1;
                evicted = Some(victim);
            }
        }
        self.order.insert((1, self.tick, key.clone()));
        self.slots.insert(key, Slot { value, uses: 1, last_used: self.tick, expires });
        evicted
    }

    pub fn purge_expired(&mut self) -> usize {
        let now = self.clock.now();
        let dead: Vec<K> = self.slots.iter().filter(|(_, s)| s.expires.is_some_and(|at| at <= now)).map(|(k, _)| k.clone()).collect();
        for key in &dead {
            self.remove_entry(key);
        }
        self.counters.expired += dead.len() as u64;
        dead.len()
    }

    pub fn get_or_insert_with(&mut self, key: K, make: impl FnOnce(&K) -> V) -> &V {
        if self.get(&key).is_none() {
            let value = make(&key);
            self.insert(key.clone(), value);
        }
        &self.slots[&key].value
    }

    /// Keys from the next victim to the safest.
    pub fn eviction_order(&self) -> impl Iterator<Item = &K> {
        self.order.iter().map(|(_, _, key)| key)
    }
}

/// Remembers the results of a function of one argument.
struct Memo<A, R, F> {
    function: F,
    known: RefCell<HashMap<A, R>>,
    calls: Cell<u32>,
}

impl<A: Hash + Eq + Clone, R: Clone, F: Fn(&dyn Fn(A) -> R, A) -> R> Memo<A, R, F> {
    fn new(function: F) -> Self {
        Memo { function, known: RefCell::new(HashMap::new()), calls: Cell::new(0) }
    }

    fn get(&self, argument: A) -> R {
        if let Some(result) = self.known.borrow().get(&argument) {
            return result.clone();
        }
        self.calls.set(self.calls.get() + 1);
        let result = (self.function)(&|a| self.get(a), argument.clone());
        self.known.borrow_mut().insert(argument, result.clone());
        result
    }
}

fn show<K: Debug + Hash + Eq + Ord + Clone, V, C: Clock>(label: &str, cache: &LfuCache<K, V, C>) {
    println!("{label:<28} order {:?} {:?}", cache.eviction_order().collect::<Vec<_>>(), cache.counters());
}

fn main() {
    let clock = ManualClock::default();
    let mut cache: LfuCache<&str, u32> = LfuCache::with_clock(3, clock.clone());
    for (key, value) in [("a", 1), ("b", 2), ("c", 3)] {
        assert_eq!(cache.insert(key, value), None);
    }
    cache.get(&"a");
    cache.get(&"a");
    cache.get(&"c");
    show("after reads of a, a, c", &cache);
    println!("insert d evicts {:?}", cache.insert("d", 4));
    println!("insert e evicts {:?}", cache.insert("e", 5));
    show("after d and e", &cache);
    println!("get b: {:?}, get a: {:?}, get e: {:?}", cache.get(&"b").copied(), cache.get(&"a").copied(), cache.get(&"e").copied());
    println!("replacing a evicts {:?}; a is now {:?}", cache.insert("a", 100), cache.get(&"a"));

    let mut sessions = LfuCache::with_clock(4, clock.clone()).ttl(30);
    sessions.insert("ann".to_string(), "token-1");
    clock.advance(10);
    sessions.insert("bob".to_string(), "token-2");
    sessions.insert_with_ttl("root".to_string(), "token-0", None);
    sessions.insert_with_ttl("guest".to_string(), "token-9", Some(5));
    clock.advance(15);
    println!("at t=25: ann {:?}, guest {:?}, {} entries", sessions.get(&"ann".to_string()).copied(), sessions.get(&"guest".to_string()).copied(), sessions.len());
    clock.advance(10);
    println!("at t=35: ann {:?}, bob {:?}", sessions.get(&"ann".to_string()).copied(), sessions.get(&"bob".to_string()).copied());
    clock.advance(100);
    println!("at t=135: purged {}, left {:?}", sessions.purge_expired(), sessions.eviction_order().collect::<Vec<_>>());
    show("sessions", &sessions);
    // A full cache first drops what has expired, and only then evicts.
    for name in ["u1", "u2", "u3"] {
        sessions.insert(name.to_string(), "t");
    }
    clock.advance(31);
    println!("insert into a full cache of expired entries evicts {:?}; {} entries", sessions.insert("u4".into(), "t"), sessions.len());

    // A closure as the clock, and computed values.
    let ticks = Cell::new(0u64);
    let mut squares = LfuCache::with_clock(5, || {
        ticks.set(ticks.get() + 1);
        ticks.get()
    })
    .ttl(1000);
    let mut computed = 0;
    for n in [3u64, 4, 3, 5, 3, 4, 6, 7, 8, 3, 9, 4] {
        let value = *squares.get_or_insert_with(n, |&n| {
            computed += 1;
            n * n
        });
        assert_eq!(value, n * n);
    }
    println!("12 lookups, {computed} computed, kept {:?}", squares.eviction_order().collect::<Vec<_>>());
    println!("{:?}; the clock was read {} times", squares.counters(), ticks.get() > 0);

    let fib = Memo::new(|recurse: &dyn Fn(u64) -> u128, n: u64| if n < 2 { n as u128 } else { recurse(n - 1) + recurse(n - 2) });
    println!("fib(150) = {} with {} calls", fib.get(150), fib.calls.get());
    println!("fib(100) = {} with {} calls", fib.get(100), fib.calls.get());
    let paths = Memo::new(|recurse: &dyn Fn((u8, u8)) -> u64, (r, c): (u8, u8)| if r == 0 || c == 0 { 1 } else { recurse((r - 1, c)) + recurse((r, c - 1)) });
    println!("lattice paths through a 16x16 grid: {} ({} cells)", paths.get((16, 16)), paths.calls.get());
    let names = Memo::new(|_: &dyn Fn(String) -> usize, s: String| s.chars().filter(|c| "aeiou".contains(*c)).count());
    println!("vowels: {} {} {}; calls {}", names.get("memoization".to_string()), names.get("rhythm".to_string()), names.get("memoization".to_string()), names.calls.get());

    let mut zero: LfuCache<u8, u8> = LfuCache::with_clock(0, ManualClock::default());
    println!("a cache without room keeps nothing: {:?} {}", zero.insert(1, 1), zero.len());
}
