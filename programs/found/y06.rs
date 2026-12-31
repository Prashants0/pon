// rustc --edition=2024 (debug and -O): prints `0 0` (`repeat_n(x, 0)` drops `x` immediately and stores `None`).
// Tovi (debug and --release): prints `clone 1` then `0 0`.
// Place: crates/tovi_front/src/std.tovi:1166 (`repeat_n` stores `Some(x)` even when `count == 0`).
use std::iter::repeat_n;
struct C(i32);
impl Clone for C {
    fn clone(&self) -> Self { println!("clone {}", self.0); C(self.0 + 1) }
}
fn main() {
    let it = repeat_n(C(1), 0);
    let it2 = it.clone();
    println!("{} {}", it.len(), it2.len());
}
