// Both debug and release: rustc rejects E0492 for borrowing the result of f through C, Tovi accepts.
use std::cell::Cell;
const fn f() -> Option<Cell<i32>> { None }
const C: Option<Cell<i32>> = f();
const R: &Option<Cell<i32>> = &C;
fn main() {}
