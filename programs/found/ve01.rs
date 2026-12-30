// ve01: the result of a thread whose JoinHandle is dropped without join() is never dropped.
// rustc: "1", "d1", "send fails: true". Pon 2886f5ee, debug and release: "2", no "d1", "send fails: false" (a channel never closes: a program that waits for that hangs).
// Base 02672141 has no threads.
use std::sync::{Arc, mpsc}; use std::thread; use std::time::Duration;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn main() {
    let a = Arc::new(5); let b = a.clone(); let h = thread::spawn(move || b); thread::sleep(Duration::from_millis(50)); drop(h);
    println!("{}", Arc::strong_count(&a));
    let h = thread::spawn(|| D(1)); thread::sleep(Duration::from_millis(50)); drop(h);
    let (tx, rx) = mpsc::channel::<i32>(); let h = thread::spawn(move || rx); thread::sleep(Duration::from_millis(50)); drop(h);
    println!("send fails: {}", tx.send(1).is_err());
}
