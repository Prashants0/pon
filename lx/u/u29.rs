use std::convert::Infallible;
trait Tr { type E; fn go(&self) -> Result<i32, Self::E>; } struct A; impl Tr for A { type E = Infallible; fn go(&self) -> Result<i32, Infallible> { Ok(7) } } fn main() { let Ok(n) = A.go(); println!("{n}"); } 
