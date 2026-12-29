#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
enum W { A(Infallible), B(Infallible, i32) } fn f(w: W) -> i32 { match w {} } fn g(w: W) -> i32 { match w { W::A(x) => match x {} } } fn main() { println!("{}", (f as fn(W) -> i32 as usize != 0)); let _ = g as fn(W) -> i32; }
