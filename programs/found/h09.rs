// a: nor if the receiver is a temporary value, even one that owns memory.
// rustc 1.100.1: prints `C("clone")`
// Tovi: prints `C("old")`
// Place: lower/list.rs method::CLONE: `!is_place(a)` gives the value itself.
#[derive(Debug)] struct C(String);
impl Clone for C { fn clone(&self) -> C { C("clone".to_string()) } }
fn main() { println!("{:?}", C("old".to_string()).clone()); }
