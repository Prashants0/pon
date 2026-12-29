#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
mod m { use std::convert::Infallible; pub struct P { x: Infallible } impl P { pub fn go(r: Result<i32, P>) -> i32 { let Ok(v) = r; v } pub fn no(self) -> i32 { match self.x {} } } } fn main() { println!("{}", m::P::go(Ok(1))); }
