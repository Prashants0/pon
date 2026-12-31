// a: foreign memory is read.
// rustc 1.100.1: prints `[3, 2, 1]`
// Tovi: prints `[41849496, 1, 41849500, 1, 41849504, 0, 3, 2, 1]`; --release: prints `[54842008, 1, 54842012, 1, 54842016, 0, 3, 2, 1]`
// Place: check/call.rs `probe` tries traits also inside the library: `self.len()` in std.tovi finds the trait of the program (in_scope is true for every trait that is not std).
trait A { fn len(&self) -> usize { 9 } }
impl<T> A for [T] {}
fn main() { println!("{:?}", vec![1, 2, 3].iter().rev().collect::<Vec<_>>()); }
