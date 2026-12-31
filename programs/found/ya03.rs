// Wrong accept (+ SIGBUS crash at runtime): Tovi accepts `const` and `static` references to temporary atomics
// (interior mutable shared borrows extended to 'static). rustc --edition 2024 refuses both with E0492.
use std::sync::atomic::{AtomicU32, Ordering};
const R: &AtomicU32 = &AtomicU32::new(5);
static S: &AtomicU32 = &AtomicU32::new(5);
fn main() {
    R.store(9, Ordering::Relaxed);
    S.store(8, Ordering::Relaxed);
    println!("{} {}", R.load(Ordering::Relaxed), S.load(Ordering::Relaxed));
}
