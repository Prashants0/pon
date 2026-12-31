// rustc (debug & -O): compiles and prints "true"; Tovi (debug & --release): crashes with stack overflow (SIGABRT, exit 134).
use std::cell::Cell;
const C: Option<Cell<i32>> = {
    let mut x: Option<Cell<i32>> = None;
    if false { x = x; }
    x
};
fn main() { println!("{}", C.is_none()); }
