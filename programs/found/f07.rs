// WRONG RESULT (silent): wrong arm. An $e:expr that is a literal still matches `literal` in an inner macro.
// rustc prints "lit lit", Tovi "tt tt".
// Place: macros.rs:237, the table for already matched (opaque) fragments.
macro_rules! i { ($e:literal) => { "lit" }; ($($e:tt)*) => { "tt" } }
macro_rules! o { ($e:expr) => { i!($e) } }
fn main() { println!("{} {}", o!(1), o!(-1)); }
