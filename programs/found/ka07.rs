// Both debug and release: rustc rejects E0492 for the borrow in the trait default, Tovi accepts.
use std::cell::Cell;
trait A {
    const X: Cell<i32>;
    const Y: &'static Cell<i32> = &Self::X;
}
fn main() {}
