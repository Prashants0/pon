use std::convert::Infallible;
fn f<T>(r: Result<T, Infallible>) -> T { let Ok(x) = r; x } fn main() { println!("{} {}", f(Ok(1)), f(Ok(String::from("a")))); }
