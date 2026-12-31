// small: other result; also in tovi74 | crates/tovi_front/src/collections.tovi VecDeque::resize, resize_with, shrink_to_fit
// Rust makes the room for all new elements once, before the first; Tovi grows push by push, so the pieces lie elsewhere. shrink_to_fit does nothing in Tovi. Repair: `self.reserve(n - self.len)` first; shrink_to_fit as in Rust or refused.
// rustc: ([0, 9, 9, 9], [])
// rustc: ([0, 9, 9, 9], [])
// rustc: ([2, 3], [4])
// Tovi 135b11480: ([0], [9, 9, 9])
// Tovi 135b11480: ([0], [9, 9, 9])
// Tovi 135b11480: ([2, 3, 4], [])
use std::collections::VecDeque;
fn main() { let mut d = VecDeque::with_capacity(3); d.push_front(0); d.resize(4, 9); println!("{:?}", d.as_slices()); let mut d = VecDeque::with_capacity(3); d.push_front(0); d.resize_with(4, || 9); println!("{:?}", d.as_slices()); let mut d = VecDeque::with_capacity(8); d.extend([1, 2, 3]); d.shrink_to_fit(); d.pop_front(); d.push_back(4); println!("{:?}", d.as_slices()); }
