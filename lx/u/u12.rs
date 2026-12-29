use std::convert::Infallible;
fn main() { let v = vec![Ok::<u8, Infallible>(1)]; let Ok(n) = v[0]; println!("{n}"); }
