// Both debug and release: rustc prints 1, Tovi dies with signal 10 storing through the slice.
use std::sync::atomic::{AtomicU8, Ordering};
static A: [AtomicU8; 1] = [AtomicU8::new(0)];
const fn id(a: &[AtomicU8]) -> &[AtomicU8] { a }
const R: &[AtomicU8] = id(&A);
fn main() {
    R[0].store(1, Ordering::Relaxed);
    println!("{}", A[0].load(Ordering::Relaxed));
}
