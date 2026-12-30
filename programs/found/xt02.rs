// medium: other result; also in pon74 | crates/pon_front/src/collections.pon VecDeque::remove
// The same mistake as xs24, which was repaired in insert only: in the middle (i * 2 == new length) Rust moves the front part, Pon the back part. Repair: `if i * 2 <= self.len` after the length went down (Rust: `let k = len - i - 1; if k < i { move the back } else { move the front }`).
// rustc: Some(1)
// rustc: ([0, 2], [])
// Pon 135b11480: Some(1)
// Pon 135b11480: ([0], [2])
use std::collections::VecDeque;
fn main() { let mut v = VecDeque::with_capacity(4); v.push_back(1); v.push_back(2); v.push_front(0); println!("{:?}", v.remove(1)); println!("{:?}", v.as_slices()); }
