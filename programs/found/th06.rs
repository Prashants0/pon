use std::collections::BinaryHeap;
fn main() { let mut v: BinaryHeap<i32> = BinaryHeap::new(); v.push(3); v.retain(|d| *d % 2 == 0 ); println!("{}", v.len()); }
