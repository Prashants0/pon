use std::collections::BinaryHeap;

fn main() {
    let mut h = BinaryHeap::from([1]);
    h.reserve(usize::MAX);
    println!("{}", h.len());
}
