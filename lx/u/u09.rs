use std::convert::Infallible;
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn f(r: Result<[D; 3], Infallible>, k: bool) { let Ok([_, x, _]) = r; if k { return; } print!("x{} ", x.0); } fn main() { f(Ok([D(1), D(2), D(3)]), true); f(Ok([D(1), D(2), D(3)]), false); println!(); }
