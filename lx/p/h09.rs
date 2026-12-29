#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
fn f(k: i32) { let mut v = a3(1); let mut n = 0; loop { n += 1; if n == 3 { break; } let [_, x, _] = v; v = if k == n { let q = a3(20 * n); q } else { [D(30 + n), x, D(40 + n)] }; let w = v; print!("w "); v = w; if n == k { continue; } print!("n "); } print!("e "); } fn main() { for k in 0..3 { f(k); println!(); } }
