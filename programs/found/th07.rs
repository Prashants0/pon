// A thread that parks sees all that was written before the unpark that let it go on.
use std::sync::Arc; use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed}; use std::thread;
fn main() {
    let turn = Arc::new(AtomicUsize::new(0)); let sum = Arc::new(AtomicU64::new(0)); let me = thread::current();
    let (t, s) = (turn.clone(), sum.clone());
    let other = thread::spawn(move || for i in 0..20000usize { while t.load(Relaxed) != 2 * i + 1 { thread::park() } s.fetch_add(i as u64, Relaxed); t.store(2 * i + 2, Relaxed); me.unpark() });
    for i in 0..20000usize { turn.store(2 * i + 1, Relaxed); other.thread().unpark(); while turn.load(Relaxed) != 2 * i + 2 { thread::park() } }
    other.join().unwrap(); println!("{}", sum.load(Relaxed));
}
