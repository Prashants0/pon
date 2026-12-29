use std::convert::Infallible;
fn f(x: Infallible) -> i32 { match x {} } fn g(x: &Infallible) -> i32 { match *x {} } fn main() { let _ = (f as fn(Infallible) -> i32, g as fn(&Infallible) -> i32); println!("ok"); }
