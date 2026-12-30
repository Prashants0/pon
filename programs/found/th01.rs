use std::cmp::Ordering;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
static LIVE: AtomicU32 = AtomicU32::new(0);
struct E(u32, String);
impl E { fn new(k: u32, i: u32) -> E { LIVE.fetch_add(1, SeqCst); E(k, format!("{i} a text that is long enough")) } }
impl Drop for E { fn drop(&mut self) { LIVE.fetch_sub(1, SeqCst); } }
struct Check { v: Vec<E>, n: usize }
impl Drop for Check { fn drop(&mut self) {
    let mut a: Vec<String> = self.v.iter().map(|e| e.1.clone()).collect();
    a.sort(); a.dedup();
    if a.len() != self.n { println!("{} of {}", a.len(), self.n) }
} }
fn keys(n: usize, how: u32) -> Vec<u32> {
    let mut x = 7u32; (0..n).map(|i| { x = x.wrapping_mul(1103515245).wrapping_add(12345); match how { 0 => x >> 8, 1 => (x >> 8) % 3, 2 => i as u32 ^ 1, 3 => n as u32 - i as u32, _ => 5 + (i % 7 == 3) as u32 } }).collect()
}
fn run(n: usize, how: u32, stop: u32, by: u32) -> bool {
    std::thread::spawn(move || {
        let mut c = Check { v: keys(n, how).into_iter().enumerate().map(|(i, k)| E::new(k, i as u32)).collect(), n };
        let mut left = stop;
        let mut tick = || { left -= 1; if left == 0 { panic!("stop") } };
        match by {
            0 => c.v.sort_by(|a, b| { tick(); a.0.cmp(&b.0) }),
            1 => c.v.sort_unstable_by_key(|a| { tick(); a.0 }),
            2 => c.v.sort_by_cached_key(|a| { tick(); a.0 }),
            _ => c.v.sort_by(|a, b| { tick(); if a.0 > b.0 { Ordering::Less } else { Ordering::Greater } }),
        }
        if by < 3 && !c.v.is_sorted_by_key(|e| e.0) { println!("not sorted") }
    }).join().is_err()
}
fn main() {
    let mut runs = 0;
    for n in [2, 3, 5, 17, 21, 40, 70, 150] { for how in 0..5 { for by in 0..4 {
        let mut stop = 1;
        while run(n, how, stop, by) { runs += 1; stop += 1 + stop / 9; }
    } } }
    println!("{} {}", runs > 1000, LIVE.load(SeqCst));
}
