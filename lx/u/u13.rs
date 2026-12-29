use std::convert::Infallible;
fn main() { let v = [Ok::<u8, Infallible>(1)]; let Ok(n) = v[0]; println!("{n}"); }
