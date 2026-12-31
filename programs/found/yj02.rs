// Fault (Low): an empty deque whose `head` is not 0 loses it when it grows (`reserve`, `extend`); Rust keeps it, so
// `as_slices` cuts somewhere else. Debug and release. The rest of yi04.
// Place: crates/tovi_front/src/collections.tovi, `grow_buffer`: `if len == 0 { 0 }` must be `head` (it fits, since cap grows).
// expected (rustc): ([1, 2, 3, 4, 5], [6, 7])      got: ([1, 2, 3, 4, 5, 6, 7], [])
use std::collections::VecDeque;
fn main() {
    let mut a: VecDeque<i32> = VecDeque::with_capacity(4);
    a.extend([1, 2, 3]);
    while a.pop_front().is_some() {}
    a.extend([1, 2, 3, 4, 5, 6, 7]);
    println!("{:?}", a.as_slices());
}
