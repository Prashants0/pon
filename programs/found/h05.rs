// a: a trait of the program replaces a built-in method.
// rustc 1.100.1: prints `[1, 2] 2`
// Tovi: prints `[200, 1] 2`
// Place: check.rs `method`: `is_generic` is true as soon as a trait has the name, and `probe` knows nothing of the built-in methods (builtin.rs), which come first in Rust. Also len, trim, abs, sqrt, unwrap.
trait A { fn push(&mut self, x: i32); }
impl A for Vec<i32> { fn push(&mut self, x: i32) { self.insert(0, x * 100); } }
fn main() { let mut v = vec![1]; v.push(2); println!("{v:?} {}", v.len()); }
