// The end of the program writes what waits for output once, however many threads end it at the same time.
use std::sync::{Arc, Barrier};
fn main() {
    let start = Arc::new(Barrier::new(8));
    print!("one line, written once");
    let all: Vec<_> = (0..8).map(|_| { let start = start.clone(); std::thread::spawn(move || { start.wait(); std::process::exit(3) }) }).collect();
    for t in all { t.join().unwrap(); }
}
