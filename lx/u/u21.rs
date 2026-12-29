use std::convert::Infallible;
fn f(x: (u8, Infallible)) -> i32 { match x {} } fn g(x: Option<Infallible>) -> i32 { let None = x; 5 } fn main() { println!("{}", g(None)); let _ = f as fn((u8, Infallible)) -> i32; }
