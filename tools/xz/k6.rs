// the same, one writer panics and poisons
use std::sync::*; use std::thread; use std::panic::*; use std::time::Duration;
fn main() { let l = RwLock::new(0u64); set();
    for _ in 0..200 { thread::scope(|s| {
        s.spawn(|| { let mut g = l.write().unwrap_or_else(|e| e.into_inner()); *g += 1; thread::sleep(Duration::from_micros(300)); });
        s.spawn(|| { let _ = catch_unwind(|| { let _g = l.write().unwrap_or_else(|e| e.into_inner()); panic!() }); });
        s.spawn(|| { let g = l.read().unwrap_or_else(|e| e.into_inner()); assert!(*g < 10000); });
    }); l.clear_poison(); }
    println!("{}", *l.read().unwrap()); }
fn set() {}
