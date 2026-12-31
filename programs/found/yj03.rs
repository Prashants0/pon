// Fault (Low): the place of the panic is `library/tovi:1:0`; rustc names the call, `6:32` (`clone_from` of RefCell is track_caller, as `clone` is, where Tovi is right).
// Place: crates/tovi_front/src/shared.tovi, `clone_from` in `impl Clone for RefCell<T>`.
use std::cell::RefCell;
fn main() {
    let (a, mut b) = (RefCell::new(1), RefCell::new(2));
    let _g = a.borrow_mut(); b.clone_from(&a);
}
