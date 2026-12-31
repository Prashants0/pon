// rustc --edition=2024 (debug and -O): exits 0, prints "42".
// Tovi: compile error[type-mismatch]: expected `&Rc<i32>`, found `&Ref<Rc<integer>>`.
// crates/tovi_front/src/check.rs:2662 blocks deref coercion when `shared_target(to).is_some()`.
use std::cell::RefCell;
use std::rc::Rc;
fn f(r: &Rc<i32>) -> i32 { **r }
fn main() {
    let c = RefCell::new(Rc::new(42));
    let g = c.borrow();
    println!("{}", f(&g));
}
