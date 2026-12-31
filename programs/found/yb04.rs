// Fault (Medium): Duration::mul_f32 and div_f32 compute in f32; rustc 1.100 computes in f64 (the factor is widened),
// so results differ, even for a factor of 1.0.
// Place: crates/tovi_front/src/time.tovi, `mul_f32` and `div_f32` (last lines of the file)
// How to see it: tovi build yb04.rs -o p && ./p     (debug and --release)
// expected (rustc 1.100.1): 1.000000007s 11.000000238s 9.090908894s 8.478000283s 859.872583ms
// got:                      1s 11s 9.090909004s 8.478000641s 859.87258ms
use std::time::Duration;
fn main() {
    let d = Duration::from_secs(10);
    let e = Duration::new(2, 700_000_000);
    println!("{:?} {:?} {:?} {:?} {:?}", Duration::new(1, 7).mul_f32(1.0), d.mul_f32(1.1), d.div_f32(1.1), e.mul_f32(3.14), e.div_f32(3.14));
}
