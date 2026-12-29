use std::convert::Infallible;
fn f(r: Result<String, Infallible>) -> String { match r { Ok(x) => x, Err(e) => match e {} } } fn main() { println!("{}", f(Ok("a".into()))); }
