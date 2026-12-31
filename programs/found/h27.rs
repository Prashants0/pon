// c: the compiler panics at assert_eq! of two types with a hand-written PartialEq (as q03; also two own types).
// rustc 1.100.1: prints `ok`
// Tovi: exit 2: error[internal-error]: internal compiler error: panicked at crates/tovi_front/src/flow.rs:408:66:
// Place: flow.rs:408 `node(NONE)`.
#[derive(Debug)] struct C(i32);
impl PartialEq<i32> for C { fn eq(&self, o: &i32) -> bool { self.0 == *o } }
fn main() { assert_eq!(C(3), 3); println!("ok"); }
