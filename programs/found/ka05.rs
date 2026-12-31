// Both debug and release: rustc rejects E0515 for returning a temporary, Tovi prints true.
use std::cell::Cell;
const fn empty() -> Option<Cell<i32>> { None }
const N: Option<Cell<i32>> = empty();
fn get() -> &'static Option<Cell<i32>> { &N }
fn main() { println!("{}",get().is_none()); }
