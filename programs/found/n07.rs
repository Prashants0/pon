// WRONG ACCEPT: `+` on references in a `const fn` (rustc E0658); found by the search on GitHub.
const fn f(x: i32) -> i32 { let t = (&x, 2); let (a, b) = t; a + b }
fn main() { println!("{}", f(3)); }
