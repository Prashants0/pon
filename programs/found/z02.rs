// rustc --edition=2024 (debug and -O): exits 0, prints "1 0".
// Tovi (debug and --release): exits 0, prints "4 1" (leaks Rc, Cell::replace result, Weak, Box).
// Discarded 1-scalar owned returns skip self.own in crates/tovi_front/src/lower.rs:1757.
use std::cell::Cell;
use std::rc::Rc;
fn main() {
    let r = Rc::new(1);
    let _ = r.clone();
    Rc::downgrade(&r);
    let c = Cell::new(r.clone());
    c.replace(Rc::new(2));
    Box::new(r.clone());
    println!("{} {}", Rc::strong_count(&r), Rc::weak_count(&r));
}
