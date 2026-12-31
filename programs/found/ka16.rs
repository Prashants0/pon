// Both debug and release: rustc rejects E0716, Tovi accepts a const fn dividend with a computed divisor.
const fn f() -> i32 { 4 }
const fn id(x: &i32) -> &i32 { x }
const X: &i32 = id(&(f() / (1 + 1)));
fn main() {}
