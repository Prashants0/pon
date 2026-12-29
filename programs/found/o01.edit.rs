// Daemon: after the edit (`g` gives an array instead of a Vec) `main` keeps the old hidden type of `a()`.
fn g() -> [i32; 3] { [1, 2, 3] }
fn a() -> impl Iterator<Item = i32> { g().into_iter() }
fn main() { for x in a() { println!("{x}"); } }
