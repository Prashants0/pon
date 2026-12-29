#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
const N: usize = 2; type A = [Infallible; N]; type R<T> = Result<T, A>; fn f(r: R<i32>) -> i32 { let Ok(n) = r; n } fn main() { println!("{}", f(Ok(3))); }
