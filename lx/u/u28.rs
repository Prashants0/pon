use std::convert::Infallible;
use std::cell::RefCell; fn main() { let c = RefCell::new(Ok::<String, Infallible>("q".into())); let Ok(s) = c.into_inner(); println!("{s}"); let o: Option<Result<u8, Infallible>> = Some(Ok(4)); if let Some(Ok(n)) = o { println!("{n}"); } match o { Some(Ok(n)) => println!("{n}"), None => {} } }
