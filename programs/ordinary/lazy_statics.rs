use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock, RwLock};
use std::sync::atomic::{AtomicUsize, Ordering};

static MADE: AtomicUsize = AtomicUsize::new(0);
static WORDS: LazyLock<HashMap<&'static str, usize>> = LazyLock::new(|| {
    MADE.fetch_add(1, Ordering::SeqCst);
    let mut m = HashMap::new();
    for w in ["one", "three", "twelve"] {
        m.insert(w, w.len());
    }
    m
});
static LOG: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static TOTAL: LazyLock<usize> = LazyLock::new(|| WORDS.values().sum::<usize>() * 2);
static NAME: LazyLock<String> = LazyLock::new(name);
static LIMITS: LazyLock<RwLock<(i32, i32)>> = LazyLock::new(|| RwLock::new((0, 10)));
static ONCE: OnceLock<Vec<u8>> = OnceLock::new();
static BROKEN: LazyLock<i32> = LazyLock::new(|| {
    let none: Option<i32> = None;
    none.expect("there is nothing")
});

fn name() -> String {
    ["pon"; 2].join("-")
}

struct Op {
    name: &'static str,
    run: fn(&[i64]) -> Option<i64>,
}
const OPS: &[Op] = &[
    Op { name: "sum", run: |v| Some(v.iter().sum()) },
    Op { name: "max", run: |v| v.iter().copied().max() },
    Op { name: "second", run: |v| { let s = v.get(1)?; Some(s * 10) } },
    Op { name: "last", run: last },
];
fn last(v: &[i64]) -> Option<i64> {
    v.last().copied()
}
static FLOATS: [(&str, fn(f64) -> f64); 3] = [("sqrt", f64::sqrt), ("half", |x| x / 2.0), ("abs", f64::abs)];

trait Shape {
    const AREA: fn(f64) -> f64;
}
struct Square;
struct Circle;
impl Shape for Square {
    const AREA: fn(f64) -> f64 = |a| a * a;
}
impl Shape for Circle {
    const AREA: fn(f64) -> f64 = |r| 3.0 * r * r;
}
fn area<S: Shape>(x: f64) -> f64 {
    S::AREA(x)
}

fn main() {
    println!("{} {}", MADE.load(Ordering::SeqCst), *NAME);
    let sums: Vec<usize> = std::thread::scope(|s| {
        let all: Vec<_> = (0..4).map(|i| s.spawn(move || {
            LOG.lock().unwrap().push(format!("t{i}"));
            WORDS["three"] + i
        })).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let mut log = LOG.lock().unwrap().clone();
    log.sort();
    println!("{sums:?} {log:?} made {}", MADE.load(Ordering::SeqCst));
    println!("{} {:?}", *TOTAL, WORDS.get("two"));
    LIMITS.write().unwrap().1 += 5;
    println!("{:?}", *LIMITS.read().unwrap());
    println!("{:?} {:?}", ONCE.get(), ONCE.get_or_init(|| b"abc".to_vec()));
    println!("{:?}", ONCE.set(vec![1]));
    for o in OPS {
        println!("{} {:?} {:?}", o.name, (o.run)(&[4, 9, 2]), (o.run)(&[]));
    }
    for (n, f) in &FLOATS {
        println!("{n} {}", f(16.0));
    }
    println!("{} {}", area::<Square>(3.0), area::<Circle>(2.0));
    static LOCAL: fn(usize) -> usize = |n| if n == 0 { 1 } else { n * LOCAL(n - 1) };
    println!("{}", LOCAL(6));
    for _ in 0..2 {
        println!("{}", std::panic::catch_unwind(|| *BROKEN).is_err());
    }
}
