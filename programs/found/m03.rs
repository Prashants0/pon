// Vec<Z>::resize on a zero-sized type with manual Clone panics with `attempt to divide by zero`.
// Cause: crates/tovi_front/src/lower/list.rs:483 calls `self.ensure_any(p, more, true, e.size)`
// when `e.size == 0 && !self.copies(elem)`, reaching library.tovi::resize which divides by `size == 0`.
// Repro: `tovi run --release --no-daemon m03.rs` exits 101 (`attempt to divide by zero`),
// while `rustc --edition 2024 -O m03.rs -o m03 && ./m03` exits 0 and prints `5`.
// Repair: guard `if e.size > 0 { self.ensure_any(p, more, true, e.size); }` in list.rs:483.

struct Z;
impl Clone for Z {
    fn clone(&self) -> Self { Z }
}

fn main() {
    let mut v: Vec<Z> = Vec::new();
    v.resize(5, Z);
    println!("{}", v.len());
}
