// Both debug and release: rustc rejects E0716 for the borrowed quotient, Tovi accepts.
const fn id(x: &i32) -> &i32 { x }
const X: &i32 = id(&(4 / (1 + 1)));
fn main() {}
