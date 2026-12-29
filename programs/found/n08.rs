// WRONG ACCEPT: a `&mut` temporary in a constant, borrowed by its value (rustc E0716); found by the search on GitHub.
const X: &i32 = id(&mut f());
const fn f() -> i32 { 1 }
const fn id(x: &i32) -> &i32 { x }
fn main() { println!("{:?}", X); }
