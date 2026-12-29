use std::convert::Infallible;
struct Loop(Box<Loop>); fn f(r: Result<i32, Loop>) -> i32 { let Ok(n) = r; n } fn main() { println!("{}", f(Ok(3))); }
