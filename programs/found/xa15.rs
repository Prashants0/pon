// Fault (Medium, needless refusal, old: tovi68 and tovi70 too): in a loop, `if let Some(mut t) = hp.peek_mut() { .. }` is refused; the borrow is taken to live on into the next round. Own guard types with Drop do the same.
// Place: the borrow check of `if let` with a value that has a Drop, in a loop (not looked for further).
// Way around: `let mut t = hp.peek_mut().unwrap();` is accepted.
// How to see it: rustc accepts and runs it; Tovi: three `error[borrow-conflict]` for `hp`.
use std::collections::BinaryHeap;
use std::ops::DerefMut;
fn main() {
    let mut hp = BinaryHeap::new();
    for i in 0..3 {
        hp.push(i);
        if let Some(mut t) = hp.peek_mut() { *t.deref_mut() = 5 - i; }
    }
    println!("{:?}", hp.into_sorted_vec());
}
