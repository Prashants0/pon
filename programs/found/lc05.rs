// Behavior both modes. Extending a deque with spare capacity 3 prints hh4 in Rust and h4 in Tovi.
use std::collections::VecDeque;
struct I(usize);
impl Iterator for I {
    type Item = i32;
    fn next(&mut self) -> Option<i32> { if self.0 == 0 { return None } self.0 -= 1; Some(1) }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (0, None) }
}
fn main() { let mut d=VecDeque::with_capacity(3); d.extend(I(4)); println!("{}",d.len()); }
