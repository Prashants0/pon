#![allow(warnings)]
use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn a3(n: i32) -> [D; 3] { [D(n), D(n + 1), D(n + 2)] } struct S { a: [D; 3], b: D, c: [D; 3] } fn s(n: i32) -> S { S { a: a3(n), b: D(n + 3), c: a3(n + 4) } }
fn f(k: i32) -> D { let v = (a3(1), a3(4)); let r = 'b: { if k == 0 { let [_, x, _] = v.0; break 'b x; } let [y, ..] = v.1; if k == 1 { break 'b y; } return y; }; print!("r "); r } fn main() { for k in 0..3 { let r = f(k); print!("= "); drop(r); println!(); } }
