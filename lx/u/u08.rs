use std::convert::Infallible;
fn f(Ok(x): Result<Vec<i32>, Infallible>) -> usize { x.len() } fn main() { println!("{}", f(Ok(vec![1]))); let c = |Ok(x): Result<i32, Infallible>| x + 1; println!("{}", c(Ok(2))); for Ok(x) in vec![Ok::<i32, Infallible>(1), Ok(2)] { println!("{x}"); } }
