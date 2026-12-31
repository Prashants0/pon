// Both debug and release: rustc prints 1, Tovi prints 0 after a store to the static.
use std::sync::atomic::{AtomicU8, Ordering};
static A: [AtomicU8; 1] = [AtomicU8::new(0)];
const fn id(a: &[AtomicU8]) -> &[AtomicU8] { a }
const R: &[AtomicU8] = id(&A);
fn main() {
    A[0].store(1, Ordering::Relaxed);
    println!("{}", R[0].load(Ordering::Relaxed));
}
