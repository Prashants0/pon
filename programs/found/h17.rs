// a: vec![x; n], resize and fill clone once too often; Rust moves the value into the last place.
// rustc 1.100.1: prints `[C(9), C(1), C(9), C(2)] [C(9), C(3)]`
// Tovi: prints `[C(9), C(9), C(9), C(9)] [C(9), C(9)]`
// Place: lower/list.rs, lower/own.rs: n clones in place of n - 1.
#[derive(Debug)] struct C(i32);
impl Clone for C { fn clone(&self) -> C { C(9) } }
fn main() { let mut v = vec![C(1); 2]; v.resize(4, C(2)); let mut a = [C(1), C(1)]; a.fill(C(3)); println!("{v:?} {a:?}"); }
