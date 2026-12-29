// Crash (SIGBUS, exit 138) on valid Rust in both debug and --release:
// Borrowing or mutating a `const` atomic puts it in a read-only Table (writable: None) in check.rs / lower/table.rs
// instead of creating a fresh stack temporary on each use. rustc --edition 2024 prints `5 5` and `9 5`.
use std::sync::atomic::{AtomicU32, Ordering};
const C: AtomicU32 = AtomicU32::new(5);
fn main() {
    let old = C.fetch_add(1, Ordering::Relaxed);
    let now = C.load(Ordering::Relaxed);
    println!("{old} {now}");
    let r = &C;
    r.store(9, Ordering::Relaxed);
    println!("{} {}", r.load(Ordering::Relaxed), C.load(Ordering::Relaxed));
}
