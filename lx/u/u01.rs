use std::convert::Infallible;
static X: Result<i32, Infallible> = Ok(1); fn main() { let Ok(v) = X; println!("{v}"); }
