use std::convert::Infallible;
fn main() { let r: Result<u8, Infallible> = Ok(1); let c = || { let Ok(n) = r; n }; println!("{}", c()); let mut w: Result<u8, Infallible> = Ok(1); let mut c = || { let Ok(n) = w; w = Ok(n + 1); }; c(); c(); println!("{w:?}"); }
