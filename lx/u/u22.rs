use std::convert::Infallible;
fn f(x: (Result<String, Infallible>, Option<String>)) -> String { match x { (Ok(a), Some(b)) => a + &b, (Ok(a), None) => a } } fn main() { println!("{} {}", f((Ok("a".into()), Some("b".into()))), f((Ok("c".into()), None))); }
