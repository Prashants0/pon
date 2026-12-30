// WRONG REFUSE (older than the pointers): `if let` / `while let` in a loop with a value whose
// `drop` uses what it borrows. The variable was dropped, for the borrow checker, on the way on
// which the pattern does not fit too.
use std::collections::{BinaryHeap, binary_heap::PeekMut};
struct Guard<'a>(&'a mut i32);
impl Drop for Guard<'_> { fn drop(&mut self) { println!("drop {}", self.0); *self.0 += 1 } }
fn lock(x: &mut i32) -> Option<Guard<'_>> { if *x > 9 { None } else { Some(Guard(x)) } }
fn main() {
    let mut n = 1;
    while let Some(g) = lock(&mut n) { *g.0 += 1; if *g.0 == 4 { break } }
    for _ in 0..3 { if let Some(g) = lock(&mut n) && *g.0 < 7 { *g.0 += 1; } else { n += 1; } }
    loop { let Some(g) = lock(&mut n) else { println!("none"); n += 1; break }; if *g.0 == 8 { drop(g); continue } *g.0 += 1; }
    let mut heap = BinaryHeap::from(vec![1, 9, 4]);
    while let Some(mut top) = heap.peek_mut() { if *top == 4 { PeekMut::pop(top); continue } if *top < 4 { break } *top -= 1; }
    println!("{n} {:?}", heap.into_sorted_vec());
}
