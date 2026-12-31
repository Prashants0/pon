// b: accepted, though Rust takes Iterator::map here.
// rustc 1.100.1: refuses: error[E0277]: expected an `FnMut(i32)` closure, found `{integer}`
// Tovi: prints `4`
// Place: as h07.
struct C;
impl Iterator for C { type Item = i32; fn next(&mut self) -> Option<i32> { None } }
impl C { fn map(&self, x: i32) -> i32 { x } }
fn main() { println!("{}", C.map(4)); }
