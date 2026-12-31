// Behavior both modes, collecting [u8; 1025] uses minimum capacity 1 in Rust (hhh3), 4 in Tovi (h3).
use std::collections::VecDeque;
struct I(usize);
impl Iterator for I {
    type Item = i32;
    fn next(&mut self) -> Option<i32> { if self.0 == 0 { return None } self.0 -= 1; Some(1) }
    fn size_hint(&self) -> (usize, Option<usize>) { print!("h"); (0, None) }
}
fn main() { let v:Vec<_>=I(3).map(|_|[0u8;1025]).collect(); println!("{}",v.len()); }
