use std::convert::Infallible;
mod m { use std::convert::Infallible; pub struct P { x: Infallible } pub fn f(r: Result<i32, P>) -> i32 { let Ok(v) = r; v } } fn main() { println!("{}", m::f(Ok(1))); }
