// a: a hand-written `ne` is not used by `==` of lists and `!=` of tuples, Option, & and Box (as q05, q06).
// rustc 1.100.1: prints `false true`
// Tovi: prints `false false`
// Place: lower/own.rs `same_values`: `!=` is `!(==)`.
struct N(i32);
impl PartialEq for N { fn eq(&self, _: &N) -> bool { true } fn ne(&self, _: &N) -> bool { true } }
fn main() { println!("{} {}", Some(N(1)) != Some(N(2)), (N(1), 1) != (N(2), 1)); }
