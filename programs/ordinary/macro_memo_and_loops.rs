//! A cache macro, `lazy`-like values and loops with labels made by macros.
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;

#[macro_use]
mod helpers {
    #[macro_export]
    macro_rules! min {
        ($x:expr $(,)?) => { $x };
        ($x:expr, $($y:expr),+ $(,)?) => { ::core::cmp::min($x, min!($($y),+)) };
    }
    macro_rules! find_first {
        ($label:lifetime: $($x:ident in $r:expr),+ ; $cond:expr) => { find_first!(@ $label [] $($x in $r),+ ; $cond) };
        (@ $label:lifetime [$($done:ident)*] $x:ident in $r:expr, $($rest:tt)+) => {
            { let mut found = None; $label: for $x in $r { let inner = find_first!(@in $label [$($done)* $x] $($rest)+); if inner.is_some() { found = inner; break $label; } } found }
        };
        (@in $label:lifetime [$($done:ident)*] $x:ident in $r:expr, $($rest:tt)+) => {
            { let mut found = None; for $x in $r { let inner = find_first!(@in $label [$($done)* $x] $($rest)+); if inner.is_some() { found = inner; break; } } found }
        };
        (@in $label:lifetime [$($done:ident)*] $x:ident in $r:expr ; $cond:expr) => {
            { let mut found = None; for $x in $r { if $cond { found = Some(($($done,)* $x)); break; } } found }
        };
    }
}

struct Memo<K, V> { known: RefCell<HashMap<K, V>>, asked: std::cell::Cell<u32> }
impl<K: Eq + Hash + Clone, V: Clone> Memo<K, V> {
    fn new() -> Self { Memo { known: RefCell::new(HashMap::new()), asked: Default::default() } }
    fn get(&self, k: K, f: impl FnOnce(&K) -> V) -> V {
        self.asked.set(self.asked.get() + 1);
        if let Some(v) = self.known.borrow().get(&k) { return v.clone(); }
        let v = f(&k);
        self.known.borrow_mut().insert(k, v.clone());
        v
    }
}

macro_rules! memoized {
    ($(fn $name:ident($cache:ident, $($arg:ident: $t:ty),+) -> $ret:ty $body:block)+) => { $(
        fn $name($cache: &Memo<($($t,)+), $ret>, $($arg: $t),+) -> $ret {
            $cache.get(($($arg.clone(),)+), |_| $body)
        }
    )+ };
}
memoized! {
    fn fib(c, n: u64) -> u64 { if n < 2 { n } else { fib(c, n - 1) + fib(c, n - 2) } }
    fn paths(c, w: u32, h: u32) -> u128 { if w == 0 || h == 0 { 1 } else { paths(c, w - 1, h) + paths(c, w, h - 1) } }
    fn edit(c, a: String, b: String) -> usize {
        match (a.chars().next(), b.chars().next()) {
            (None, _) => b.chars().count(),
            (_, None) => a.chars().count(),
            (Some(x), Some(y)) => {
                let (ra, rb) = (a[x.len_utf8()..].to_string(), b[y.len_utf8()..].to_string());
                if x == y { edit(c, ra, rb) }
                else { 1 + min!(edit(c, ra.clone(), b.clone()), edit(c, a.clone(), rb.clone()), edit(c, ra, rb)) }
            }
        }
    }
}

struct Config { text: &'static str, parsed: OnceCell<Vec<(String, i64)>> }
macro_rules! getters {
    ($($name:ident: $key:literal or $default:expr),* $(,)?) => {
        impl Config { $(fn $name(&self) -> i64 { self.all().iter().find(|(k, _)| k == $key).map(|p| p.1).unwrap_or($default) })* }
    };
}
getters! { width: "width" or 80, height: "height" or 25, depth: "depth" or i64::from(u8::MAX) }
impl Config {
    fn all(&self) -> &[(String, i64)] {
        self.parsed.get_or_init(|| {
            println!("(parsing)");
            self.text.split(';').filter_map(|p| p.split_once('=')).filter_map(|(k, v)| Some((k.trim().to_string(), v.trim().parse().ok()?))).collect()
        })
    }
}

fn main() {
    let c = Memo::new();
    println!("{} asked {} times, {} known", fib(&c, 80), c.asked.get(), c.known.borrow().len());
    println!("{}", paths(&Memo::new(), 30, 30));
    let c = Memo::new();
    for (a, b) in [("kitten", "sitting"), ("", "abc"), ("grün", "grau"), ("same", "same")] {
        println!("{a:?} {b:?} {}", edit(&c, a.to_string(), b.to_string()));
    }
    println!("{:?}", find_first!('all: a in 1..40, b in a..40, c in b..60; a * a + b * b == c * c && a + b + c == 84));
    println!("{:?}", find_first!('x: a in 1..3u8, b in 5..7u8; a > b));
    println!("{}", min!(3, 1 + 1, 7,));
    let config = Config { text: "width = 132; height=x; depth= -4 ;;", parsed: OnceCell::new() };
    println!("{} {} {}", config.width(), config.height(), config.depth());
}

#[test]
fn smallest() { assert_eq!(min!(5), 5); assert_eq!(min!("b", "a"), "a"); }
