// Statics with a lock around something that owns memory, in a program with threads: the code that makes them can have
// landings for a panic, and nothing could run them while compiling.
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, RwLock};

struct Pool { items: Mutex<Vec<String>>, name: &'static str }
static NUMBERS: Mutex<Vec<i32>> = Mutex::new(Vec::new());
static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MAP: Mutex<BTreeMap<String, Vec<i32>>> = Mutex::new(BTreeMap::new());
static QUEUE: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static LAST: RwLock<Option<Box<str>>> = RwLock::new(None);
static POOL: Pool = Pool { items: Mutex::new(Vec::new()), name: "pool" };
const EMPTY: Mutex<Vec<u8>> = Mutex::new(vec![]);
static MANY: [Mutex<Vec<u8>>; 2] = [EMPTY; 2];
thread_local! { static OWN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; }

fn main() {
    let all: Vec<_> = (0..4).map(|i| std::thread::spawn(move || {
        NUMBERS.lock().unwrap().push(i);
        NAMES.lock().unwrap().push(format!("t{i}"));
        MAP.lock().unwrap().entry(format!("k{}", i % 2)).or_default().push(i);
        MANY[i as usize % 2].lock().unwrap().push(i as u8);
        OWN.with_borrow_mut(|o| o.push(i.to_string()));
        OWN.with_borrow(|o| o.len())
    })).collect();
    let lens: Vec<usize> = all.into_iter().map(|t| t.join().unwrap()).collect();
    QUEUE.lock().unwrap().push_back("q".into());
    *LAST.write().unwrap() = Some("last".into());
    POOL.items.lock().unwrap().push("x".into());
    NUMBERS.lock().unwrap().sort();
    NAMES.lock().unwrap().sort();
    for v in MAP.lock().unwrap().values_mut() { v.sort() }
    for m in &MANY { m.lock().unwrap().sort() }
    println!("{lens:?} {:?} {:?} {:?}", NUMBERS.lock().unwrap(), NAMES.lock().unwrap(), MAP.lock().unwrap());
    println!("{:?} {:?} {} {:?} {:?} {}", QUEUE.lock().unwrap(), LAST.read().unwrap(), POOL.name, POOL.items, MANY, OWN.with_borrow(|o| o.len()));
    let failed = std::panic::catch_unwind(|| {
        let mut names = NAMES.lock().unwrap();
        names.push("a".into());
        let i = names.len() + 5;
        names[i].len()
    });
    println!("{} {} {:?}", failed.is_err(), NAMES.is_poisoned(), NAMES.lock().unwrap_or_else(|e| e.into_inner()));
}
