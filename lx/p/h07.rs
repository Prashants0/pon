#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
fn main() { for [x, _, z] in [a3(1), a3(4), a3(7)] { if x.0 == 4 { continue; } print!("x{} ", x.0); } println!(); let mut it = vec![a3(1), a3(4), a3(7)].into_iter(); while let Some([_, y, _]) = it.next() { if y.0 == 5 { break; } print!("y{} ", y.0); } print!("e "); }
