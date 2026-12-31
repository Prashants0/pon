// Silent wrong result in `tovi build` (prints `5 7` and `5 6 5` instead of `7 7` and `6 6 6`) AND crash (SIGBUS, exit 138) in `tovi run`:
// `static B: &AtomicU32 = &A` and `static P: (&AtomicU32, &AtomicU32) = (&A, &A)` copy A's initial value into
// separate table entries instead of referencing A's writable static symbol (consts.rs / lower/table.rs).
use std::sync::atomic::{AtomicU32, Ordering};
static A: AtomicU32 = AtomicU32::new(5);
static B: &AtomicU32 = &A;
static P: (&AtomicU32, &AtomicU32) = (&A, &A);
fn main() {
    B.fetch_add(2, Ordering::Relaxed);
    println!("{} {}", A.load(Ordering::Relaxed), B.load(Ordering::Relaxed));
    P.0.fetch_add(1, Ordering::Relaxed);
    println!("{} {} {}", A.load(Ordering::Relaxed), P.0.load(Ordering::Relaxed), P.1.load(Ordering::Relaxed));
}
