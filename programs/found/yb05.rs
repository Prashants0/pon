// Fault (Medium): `{:?}` of a Duration ignores width, fill and alignment. Tables of times lose their columns.
// Place: crates/tovi_front/src/time.tovi, `impl Debug for Duration`
// Rust pads (default: left; the width counts characters, so `µs` is two), and `0` in `{:010?}` pads with spaces.
// How to see it: tovi build yb05.rs -o p && ./p     (debug and --release)
// expected (rustc): [2.5s      ] [      2.5s] [***2.5s****] [2.5s      ] [       5µs]
// got:              [2.5s] [2.5s] [2.5s] [2.5s] [5µs]
use std::time::Duration;
fn main() {
    let d = Duration::from_millis(2500);
    println!("[{:10?}] [{:>10?}] [{:*^11.1?}] [{:010?}] [{:>10?}]", d, d, d, d, Duration::from_micros(5));
}
