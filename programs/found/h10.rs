// a: extend_from_slice and concat copy bits where Clone is hand-written.
// rustc 1.100.1: prints `[C(1), C(9)] [C(9), C(9)]`
// Tovi: prints `[C(1), C(2)] [C(3), C(4)]`
// Place: lower/list.rs: `if !owns(elem) { append_plain }`.
#[derive(Debug)] struct C(i32);
impl Clone for C { fn clone(&self) -> C { C(9) } }
fn main() { let mut a = vec![C(1)]; a.extend_from_slice(&[C(2)]); println!("{:?} {:?}", a, [[C(3)], [C(4)]].concat()); }
