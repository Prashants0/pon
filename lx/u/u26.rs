use std::convert::Infallible;
mod m { use std::convert::Infallible; pub enum E { A(i32), B(Infallible) } #[non_exhaustive] pub enum N { A(i32), B(Infallible) } } fn main() { let m::E::A(x) = m::E::A(1); let m::N::A(y) = m::N::A(2); println!("{x} {y}"); }
