#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
fn f(r: Result<i32, std::ops::Range<Infallible>>, q: Option<std::num::Wrapping<Infallible>>) -> i32 { let Ok(n) = r; let None = q; n } fn main() { println!("{}", f(Ok(3), None)); }
