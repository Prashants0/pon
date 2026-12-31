// a: an inherent `&self` method goes before a `self` method of Iterator (or Ord::max).
// rustc 1.100.1: prints `4`
// Tovi: prints `-1`
// Place: check.rs `method`/`is_generic`: a type without own trait methods of that name does not get to `probe`, the inherent function is taken.
struct C(i32);
impl Iterator for C { type Item = i32; fn next(&mut self) -> Option<i32> { self.0 += 1; if self.0 < 5 { Some(self.0) } else { None } } }
impl C { fn count(&self) -> i32 { -1 } }
fn main() { println!("{}", C(0).count()); }
