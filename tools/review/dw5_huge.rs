// One frame larger than the whole stack
use std::hint::black_box;
#[inline(never)]
fn a<const N: usize>(k: usize) -> u64 { let mut x = [0u64; N]; let y = black_box(&mut x); y[k] = 1; y[k + 1] + 5 }
fn main() { println!("begin"); println!("{}", a::<3000000>(black_box(4))); }
