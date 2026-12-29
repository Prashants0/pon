use std::convert::Infallible;
fn main() { let Ok(s) = "x".parse::<String>(); println!("{s}"); let Ok(n) = u64::try_from(5u32); println!("{n}"); }
