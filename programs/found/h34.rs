// d: peek_mut is there, but "`*` cannot be applied to `PeekMut`"; the fix "remove `*`" does not compile.
// rustc 1.100.1: prints `[0, 1]`
// Tovi: exit 1: error[bad-operator]: `*` cannot be applied to `PeekMut<integer>`, which is not a reference
// Place: check.rs bad-operator; PeekMut without Deref.
fn main() {
    let mut h = std::collections::BinaryHeap::from([1, 5]);
    *h.peek_mut().unwrap() = 0;
    println!("{:?}", h.into_sorted_vec());
}
