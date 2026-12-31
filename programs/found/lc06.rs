// Behavior both modes. From<Vec<_>> loses spare capacity, changing observable size_hint calls. Rust h6, Tovi hh6.
use std::collections::VecDeque;
struct I(usize);
impl Iterator for I {
    type Item = i32;
    fn next(&mut self) -> Option<i32> { if self.0 == 0 { return None } self.0 -= 1; Some(1) }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (0, None) }
}
fn main() { let mut v=Vec::with_capacity(9); v.push(0); let mut d=VecDeque::from(v); d.extend(I(5)); println!("{}",d.len()); }
