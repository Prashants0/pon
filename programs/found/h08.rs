// a: a hand-written Clone is not called if the type owns nothing on the heap.
// rustc 1.100.1: prints `C(9)`
// Tovi: prints `C(1)`
// Place: lower/list.rs method::CLONE: `if !owns(t) { deliver }` does not ask `custom(Clone)`.
#[derive(Debug)] struct C(i32);
impl Clone for C { fn clone(&self) -> C { C(9) } }
fn main() { let c = C(1); println!("{:?}", c.clone()); }
