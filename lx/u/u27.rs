use std::convert::Infallible;
fn f(r: Result<i32, Infallible>) -> i32 { let Ok(n) | Err(n) = r.map_err(|e| match e {}); n } fn main() { println!("{}", f(Ok(3))); }
