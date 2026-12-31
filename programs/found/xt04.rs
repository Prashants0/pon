// medium: other result; also in tovi74 | crates/tovi_front/src/collections.tovi VecDeque::rotate_right
// rotate_right(n) with n * 2 == len: Rust brings n elements from the back to the front; Tovi calls rotate_left(len - n), which at a tie goes the other way. Repair: a loop of its own for `n <= len - n`.
// rustc: ([2, 3], [0, 1])
// Tovi 135b11480: ([2, 3, 0, 1], [])
use std::collections::VecDeque;
fn main() { let mut d = VecDeque::with_capacity(8); d.extend([0, 1, 2, 3]); d.rotate_right(2); println!("{:?}", d.as_slices()); }
