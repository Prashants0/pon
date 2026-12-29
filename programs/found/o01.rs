// Daemon: after the edit (`g` gives an array instead of a Vec) `main` keeps the old hidden type of `a()`.
fn g() -> Vec<i32> { vec![1, 2] }
fn a() -> impl Iterator<Item = i32> { g().into_iter() }
fn main() { for x in a() { println!("{x}"); } }
