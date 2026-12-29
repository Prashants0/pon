use std::convert::Infallible;
fn main() { let b = Box::new(Ok::<u8, Infallible>(1)); let Ok(n) = *b; println!("{n}"); }
