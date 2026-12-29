use std::convert::Infallible;
fn main() { let r: &Result<u8, Infallible> = &Ok(1); match r { Ok(n) => println!("{n}"), Err(_) => println!("no") } }
