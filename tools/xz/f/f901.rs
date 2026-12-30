use std::thread;
fn main() {
    let mut n = 0u64;
    thread::scope(|s| {
        for _ in 0..4 { s.spawn(|| for _ in 0..1_000_000 { n += std::hint::black_box(1) }); }
    });
    println!("{n}");
}
