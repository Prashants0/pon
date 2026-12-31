// rustc (debug & -O): compile error (unconditional panic: divide by zero in const fn); Tovi (debug & --release): accepts and prints "1".
const fn f(b: bool) -> i32 { if b { 1 } else { 1 / 0 } }
const X: i32 = f(true);
fn main() { println!("{}", X); }
