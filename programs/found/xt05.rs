// small: other result; also in tovi74 | crates/tovi_front/src/collections.tovi VecDeque::make_contiguous
// Where the front piece and the free room allow it Rust keeps the head at another place than 0 (cases in library/alloc/src/collections/vec_deque/mod.rs make_contiguous); Tovi always moves everything to 0. Repair: the same cases.
// rustc: [0, 1, 2]
// rustc: ([0, 1, 2], [77])
// Tovi 135b11480: [0, 1, 2]
// Tovi 135b11480: ([0, 1, 2, 77], [])
use std::collections::VecDeque;
fn main() { let mut d = VecDeque::with_capacity(4); d.push_back(2); d.push_front(1); d.push_front(0); println!("{:?}", d.make_contiguous()); d.push_back(77); println!("{:?}", d.as_slices()); }
