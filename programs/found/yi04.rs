// Fault (Low): a VecDeque made from an array, by `clone` or `collect` of a known number, or grown by `append`, has not the
// capacity of Rust (at least 4, where Rust takes exactly 3). To be seen in when `size_hint` is called and in `as_slices`.
// Debug and release. Older than the review, left over from lc05/lc06.
// Place: crates/tovi_front/src/collections.tovi: `FromIterator for VecDeque` calls `take_in`, whose `reserve` never makes less than
// 4 places (Rust: exactly as many as come); `append` pushes one by one (Rust reserves `other.len()` at once).
// How to see it: tovi run --no-daemon yi04.rs
// expected (rustc): hh / hh / ([0], [1, 2, 3, 4, 5, 6, 7])      got: h / h / ([0, 1, 2, 3, 4, 5, 6, 7], [])
use std::collections::VecDeque;
struct I(u32);
impl Iterator for I {
    type Item = i32;
    fn next(&mut self) -> Option<i32> { if self.0 == 0 { None } else { self.0 -= 1; Some(1) } }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (0, None) }
}
fn main() {
    let mut a = VecDeque::from([1, 2, 3]);
    let mut b = a.clone();
    a.pop_front();
    a.extend(I(2));
    println!();
    b.pop_front();
    b.extend(I(2));
    println!();
    let mut d = VecDeque::from([1, 2, 3]);
    d.push_front(0);
    d.extend([4, 5, 6, 7]);
    println!("{:?}", d.as_slices());
}
