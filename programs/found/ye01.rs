// Fault (Low): accepts invalid Rust: a reference to a temporary value of a block's last expression leaves the block
// behind a `*`, a field or an index. No wrong memory use was seen: Tovi keeps the temporary to the end of the `let`'s block.
// Older than the review for Box, String and Vec (15532cb0 too); new with 0c8f218d for Rc and for `borrow()`.
// Place: crates/tovi_front/src/check.rs:922, `extend`, K::Ref: after the walk over Field, Index, Part and Deref it calls
// `extend(of)`, which goes on into the last expression of a K::Block. Rust does that only when the block stands directly
// behind the `&` (`let r = &{ &N(1) };` is valid), not when a place expression is in between.
// How to see it: tovi check ye01.rs
// expected (rustc): error[E0716]: temporary value dropped while borrowed (three times)
// got: accepted, prints 1 2 [2, 3]
use std::rc::Rc;
struct N(i32);
fn main() {
    let a = &*{ &*Rc::new(N(1)) };
    let b = &{ &Box::new(N(2)) }.0;
    let c = &{ &vec![1, 2, 3] }[1..];
    println!("{} {} {:?}", a.0, b, c);
}
