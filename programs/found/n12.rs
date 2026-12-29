// CRASH: the pattern `Some(q)` for a value of a struct (rustc E0308): index out of bounds in check/choice.rs:47; found by the search on GitHub.
struct P { n: i32 }
fn f(p: P) -> i32 { let x = if let Some(q) = p { q } else { &3 }; *x }
fn main() { println!("{}", f(P { n: 1 })); }
