// Fault (Medium, rest of ly03): cbrt is much faster than in 95027e09, but still 1.4 times (f64) and 1.8 times (f32) as slow as in rustc.
// Place: crates/pon_front/src/sys_linux.pon:1078 (f64) and :1131 (f32). Every bit is right.
// How to see it: on Linux, `pon build --release lz04.rs -o a && ./a` beside rustc -O.
// Expected (rustc -O): f64 14.3 ns, f32 6.2 ns.  Got: 20.7 ns, 11.5 ns (95027e09: 33 and 31).
use std::time::Instant;
fn main() {
    let n = 20_000_000u64;
    let (t, mut s) = (Instant::now(), 0.0f64); for i in 0..n { s += (i as f64).cbrt(); } println!("f64 {:.1} ns {s}", t.elapsed().as_nanos() as f64 / n as f64);
    let (t, mut s) = (Instant::now(), 0.0f32); for i in 0..n { s += (i as f32).cbrt(); } println!("f32 {:.1} ns {s}", t.elapsed().as_nanos() as f64 / n as f64);
}
