use std::sync::{Arc, RwLock, atomic::{AtomicBool, Ordering}};
use std::thread;
use std::time::Duration;
fn main() {
    let l = Arc::new((RwLock::new(0u32), AtomicBool::new(false)));
    let readers: Vec<_> = (0..6).map(|_| { let l = l.clone(); thread::spawn(move || while !l.1.load(Ordering::SeqCst) {
        let g = l.0.read().unwrap(); thread::sleep(Duration::from_millis(1)); assert!(*g < 6);
    }) }).collect();
    thread::sleep(Duration::from_millis(20));
    for _ in 0..5 { *l.0.write().unwrap() += 1; }
    l.1.store(true, Ordering::SeqCst);
    for r in readers { r.join().unwrap(); }
    println!("{}", *l.0.read().unwrap());
}
