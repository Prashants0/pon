use std::convert::Infallible;
mod m { use std::convert::Infallible; pub struct P { x: Infallible } } fn f(r: Result<i32, m::P>) -> i32 { let Ok(v) = r; v } fn main() { println!("{}", f(Ok(1))); }
