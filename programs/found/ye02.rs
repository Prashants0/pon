// Fault (Medium): `let _ = &VALUE;` drops the temporary value at once instead of at the end of the block. A guard of a
// RefCell is given back too early, so a program that panics in Rust goes on in Tovi, and destructors run in another order.
// Also `let _ = &*rc();`, `let _ = &v().field;`, `let _ = Some(&v());`, `let _: &T = &v();`. Debug and release.
// Older than the review (15532cb0 too). `let _x = &VALUE;` and `let _ = VALUE;` are right.
// Place: crates/tovi_front/src/lower.rs:2007: a `let` with WILD is evaluated like a statement (To::Nowhere) and all its
// temporary values are dropped by `unwind(temps)`, also those that check.rs `extend` has marked LASTS.
// (`_ = &VALUE;` without `let` does drop at once in Rust; that one is right.)
// How to see it: tovi run --no-daemon ye02.rs
// expected (rustc): end / drop 1 / true      got: drop 1 / end / false
use std::cell::RefCell;
struct N(i32);
impl Drop for N {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}
fn main() {
    {
        let _ = &N(1);
        println!("end");
    }
    let c = RefCell::new(5);
    let _ = &c.borrow_mut();
    println!("{}", c.try_borrow().is_err());
}
