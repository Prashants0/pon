use std::thread;
fn main() {
    let mut n = 0u64;
    thread::scope(|s| {
        let mut start = || { s.spawn(|| for _ in 0..1_000_000 { n += std::hint::black_box(1) }); };
        start(); start(); start(); start();
    });
    println!("{n}");
}
