// two writers and one reader, no panic
use std::sync::*; use std::thread; use std::time::Duration;
fn main() { let l = RwLock::new(0u64);
    for i in 0..400 { thread::scope(|s| {
        s.spawn(|| { let mut g = l.write().unwrap(); *g += 1; if i % 4 == 0 { thread::sleep(Duration::from_micros(300)); } });
        s.spawn(|| { let mut g = l.write().unwrap(); *g += 1; });
        s.spawn(|| { let g = l.read().unwrap(); assert!(*g < 10000); });
    }); }
    println!("{}", *l.read().unwrap()); }
