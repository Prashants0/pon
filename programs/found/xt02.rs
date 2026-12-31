// medium: other result; also in tovi74 | crates/tovi_front/src/collections.tovi VecDeque::remove
// The same mistake as xs24, which was repaired in insert only: in the middle (i * 2 == new length) Rust moves the front part, Tovi the back part. Repair: `if i * 2 <= self.len` after the length went down (Rust: `let k = len - i - 1; if k < i { move the back } else { move the front }`).
// rustc: Some(1)
// rustc: ([0, 2], [])
// Tovi 135b11480: Some(1)
// Tovi 135b11480: ([0], [2])
use std::collections::VecDeque;
fn main() { let mut v = VecDeque::with_capacity(4); v.push_back(1); v.push_back(2); v.push_front(0); println!("{:?}", v.remove(1)); println!("{:?}", v.as_slices()); }
