// WRONG RESULT (silent). A `literal` with a minus is written back without parentheses: -1.abs() is -(1.abs()).
// rustc prints "1 4 1", Tovi "-1 -4 -1".
// Place: macros.rs, rendering of $e: only expr gets parentheses.
macro_rules! abs { ($l:literal) => { $l.abs() } }
macro_rules! sq { ($l:literal) => { $l.pow(2) } }
fn main() { println!("{} {} {}", abs!(-1i32), sq!(-2i32), abs!(-1i64)); }
