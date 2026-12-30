use std::sync::{Arc, Condvar, Mutex};
use std::collections::VecDeque;
use std::thread;
struct Queue { items: Mutex<(VecDeque<u64>, bool)>, more: Condvar, room: Condvar }
fn main() {
    let pair = Arc::new((Mutex::new(0u32), Condvar::new()));
    let p2 = pair.clone();
    let rounds = 20000u32;
    let t = thread::spawn(move || {
        let (m, c) = &*p2;
        for i in 0..rounds { let mut g = m.lock().unwrap(); while *g != 2 * i + 1 { g = c.wait(g).unwrap(); } *g += 1; drop(g); c.notify_one(); }
    });
    let (m, c) = &*pair;
    for i in 0..rounds { let mut g = m.lock().unwrap(); *g += 1; c.notify_one(); g = c.wait_while(g, |v| *v != 2 * i + 2).unwrap(); assert_eq!(*g, 2 * i + 2); }
    t.join().unwrap();
    println!("ping pong {}", *m.lock().unwrap());
    let q = Arc::new(Queue { items: Mutex::new((VecDeque::new(), false)), more: Condvar::new(), room: Condvar::new() });
    let mut eat = Vec::new();
    for _ in 0..4 { let q = q.clone(); eat.push(thread::spawn(move || { let mut sum = 0u64; let mut n = 0u64; loop {
        let mut g = q.items.lock().unwrap();
        loop { if let Some(x) = g.0.pop_front() { drop(g); q.room.notify_one(); sum += x; n += 1; break } if g.1 { return (sum, n) } g = q.more.wait(g).unwrap(); }
    } })); }
    let mut make = Vec::new();
    for k in 0..4u64 { let q = q.clone(); make.push(thread::spawn(move || for i in 0..5000u64 {
        let mut g = q.items.lock().unwrap(); while g.0.len() >= 3 { g = q.room.wait(g).unwrap(); } g.0.push_back(k * 5000 + i); drop(g); q.more.notify_one();
    })); }
    for m in make { m.join().unwrap(); }
    q.items.lock().unwrap().1 = true; q.more.notify_all();
    let mut all = (0, 0); for e in eat { let (a, b) = e.join().unwrap(); all.0 += a; all.1 += b; }
    println!("queue {all:?}");
}
