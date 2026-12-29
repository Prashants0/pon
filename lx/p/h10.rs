#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
fn t(x: [D; 3], y: D) -> [D; 3] { x } fn f(k: i32) -> Option<()> { let v = s(1); let r = t(v.a, { let [_, m, _] = v.c; if k == 0 { None? } m }); let [_, z, _] = r; if k == 1 { None? } print!("z{} ", z.0); let u = t([z, D(50), D(51)], D(60)); let [a @ .., _] = u; print!("a "); Some(()) } fn main() { for k in 0..3 { f(k); println!(); } }
