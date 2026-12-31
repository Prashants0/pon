// Fault (Medium): accepted, but no valid Rust: `len()` and `rev()` on env::vars() and env::vars_os().
// Place: crates/tovi_front/src/process.tovi, ExactSizeIterator and DoubleEndedIterator for Vars and VarsOs
// How to see it: tovi check yb07.rs
// expected (rustc): E0599 `no method named len found for struct Vars`, E0277 `Vars: DoubleEndedIterator` is not
// satisfied      got: accepted
fn main() {
    println!("{}", std::env::vars().len() > 0);
    println!("{}", std::env::vars_os().rev().count() > 0);
}
