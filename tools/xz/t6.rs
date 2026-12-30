// xz06 (heavy, all targets, debug and --release; seen at a90b3d15c): `unwrap`, `expect`, `unwrap_err` and `expect_err`
// on a Result that is a temporary do not drop the error (or value) when they panic. In Rust it is dropped while
// unwinding. With `m.lock().unwrap()` on a poisoned Mutex or RwLock the guard in the PoisonError is never dropped, so
// THE LOCK STAYS LOCKED FOR EVER: the next thread that locks it waits without end. That is the commonest line there is
// with locks. The same holds for `tx.send(x).unwrap()` with the receiver gone, `Rc::try_unwrap(a).unwrap()`,
// `cell.set(x).unwrap()`, `v.try_into().unwrap()`. A Result in a variable (`let r = f(); r.unwrap()`) is right.
// rustc: error dropped / true / lock is free: true / second thread done: true, exit 0
// Pon:   true / lock is free: false, then no end (exit 142 with an alarm)
// Place: crates/pon_front/src/lower/holder.rs, `disappoint` (called from line 142): what stands in the temporary `p`
// is `moved` and nobody owns it; it is not among what a landing pad cleans while the text is written and at the panic.
// Repair: when `moved`, enter the part `(p, t, part)` as an owned value to clean up before `show_at`/`panic_with`.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, TryLockError};
use std::thread;
#[derive(Debug)]
struct E;
impl Drop for E { fn drop(&mut self) { println!("error dropped"); } }
fn f() -> Result<i32, E> { Err(E) }
fn main() {
    println!("{}", catch_unwind(|| f().unwrap()).is_err());
    let m = Mutex::new(1);
    let _ = catch_unwind(AssertUnwindSafe(|| { let _g = m.lock().unwrap(); panic!("poison it") }));
    thread::scope(|s| { let _ = s.spawn(|| *m.lock().unwrap() += 1).join(); });
    println!("lock is free: {}", !matches!(m.try_lock(), Err(TryLockError::WouldBlock)));
    let r = thread::scope(|s| s.spawn(|| *m.lock().unwrap() += 1).join().is_err());
    println!("second thread done: {r}");
}
