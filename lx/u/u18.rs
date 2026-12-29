use std::convert::Infallible;
fn f(x: Result<Infallible, String>) -> String { let Err(e) = x; e } fn main() { println!("{}", f(Err("bad".to_string()))); }
