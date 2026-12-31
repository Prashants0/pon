// d: "`W` has no method `len`", and `*w` "is not a reference", though Deref is implemented.
// rustc 1.100.1: prints `1`
// Tovi: exit 1: error[unknown-method]: `W` has no method `len`
// Place: check.rs `method`, bad-operator: an `impl Deref` is accepted but never used.
use std::ops::Deref;
struct W(Vec<i32>);
impl Deref for W { type Target = Vec<i32>; fn deref(&self) -> &Vec<i32> { &self.0 } }
fn main() { println!("{}", W(vec![1]).len()); }
