// Fault (Low): `append` leaves `head` of the emptied deque where it was; Rust sets it to 0. To be seen in `as_slices`.
// Debug and release. Place: crates/tovi_front/src/collections.tovi, `VecDeque::append`: after the loop, `other.head = 0` is missing.
// expected (rustc): ([4, 5], []) [1, 2, 3]      got: ([4], [5]) or another cut
use std::collections::VecDeque;
fn main() {
    let mut a: VecDeque<i32> = VecDeque::with_capacity(4);
    a.extend([1, 2, 3]);
    let mut b = VecDeque::new();
    b.append(&mut a);
    a.push_back(4);
    a.push_back(5);
    println!("{:?} {b:?}", a.as_slices());
}
