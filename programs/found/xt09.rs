// medium: other result | crates/tovi_front/src/types.rs kind_of (repr)
// Rest of xs15: std::cmp::Ordering is `repr(i8)`, its discriminant hashes as i8; Tovi hashes an isize, so every hash of it is another one. Repair: write `#[repr(i8)]` at Ordering in the library, or name it in kind_of.
// rustc: i8 -1
// rustc: i8 -1
// rustc: isize 1
// Tovi 135b11480: isize -1
// Tovi 135b11480: i8 -1
// Tovi 135b11480: isize 1
use std::{cmp::Ordering, hash::{Hash, Hasher}, mem::discriminant};
struct H; impl Hasher for H { fn finish(&self) -> u64 { 0 } fn write(&mut self, b: &[u8]) { println!("bytes {b:?}"); } fn write_i8(&mut self, x: i8) { println!("i8 {x}"); } fn write_isize(&mut self, x: isize) { println!("isize {x}"); } }
fn main() { discriminant(&Ordering::Less).hash(&mut H); Ordering::Less.hash(&mut H); discriminant(&Some(1)).hash(&mut H); }
