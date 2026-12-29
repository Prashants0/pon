#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
enum E { A([D; 3], D), B(D, [D; 3]) } fn f(k: i32) { let mut e = E::A(a3(1), D(4)); if let E::A([_, x, _], _) = e { print!("x{} ", x.0); if k == 0 { return; } e = E::B(D(10), a3(11)); } else { return; } if k == 1 { print!("w "); return; } if let E::B(_, [p, ..]) = e { print!("p{} ", p.0); } } fn main() { for k in 0..3 { f(k); println!(); } }
