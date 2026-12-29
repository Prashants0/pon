// rustc --edition=2024 (debug and -O): exits 0, prints "1".
// Pon (debug and --release): panics (exit 101) "RefCell already mutably borrowed".
// Discarded 1-scalar owned return value (RefMut) is never dropped (crates/pon_front/src/lower.rs:1757).
use std::cell::RefCell;
fn main() {
    let c = RefCell::new(1);
    c.borrow_mut();
    println!("{}", *c.borrow());
}
