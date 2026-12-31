// Both debug and release: rustc rejects E0515, Tovi returns a reference to the quotient and prints 2.
fn f() -> &'static i32 { &(4 / (1 + 1)) }
fn main() { println!("{}", f()); }
