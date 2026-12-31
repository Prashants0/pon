// medium: other result; also in tovi74 | crates/tovi_front/src/collections.tovi VecDeque::drain
// Rust closes the gap by moving the shorter side (head moves on by the number taken if the front is shorter; head 0 if nothing is left); Tovi always joins the back part. Seen by as_slices and fill_buf. Repair: the cases of drain.rs (join_head_and_tail_wrapping).
// rustc: [1, 2]
// rustc: ([0, 3, 4, 5, 6, 7], [8, 9])
// Tovi 135b11480: [1, 2]
// Tovi 135b11480: ([0, 3, 4, 5, 6, 7, 8, 9], [])
use std::collections::VecDeque;
fn main() { let mut d = VecDeque::with_capacity(8); d.extend(0..8); println!("{:?}", d.drain(1..3).collect::<Vec<_>>()); d.push_back(8); d.push_back(9); println!("{:?}", d.as_slices()); }
