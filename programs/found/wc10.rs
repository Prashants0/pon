use std::convert::Infallible;
fn main() { let r: &Result<u8, Infallible> = &Ok(1); let Ok(n) = r; println!("{n}"); }
