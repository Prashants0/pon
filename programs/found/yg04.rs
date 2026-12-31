// Fault (Low): accepts invalid Rust in constants: a temporary value with a destructor behind `*`, a field or an index of a block.
// Older than the review (8c621ecf too); `&N(7).0` without the block is refused rightly. No wrong memory use, prints 7 7.
// Place: crates/tovi_front/src/check.rs:911, `extend` with FOREVER: since eaea9226 the walk stops at such a block, but nothing
// then says that the temporary value would have to be dropped inside of the constant (see fixed.rs for the refusal of `&N(7).0`).
// How to see it: tovi check yg04.rs
// expected (rustc): error[E0493]: destructor of `N` cannot be evaluated at compile-time (twice)      got: accepted
struct N(i32);
impl Drop for N { fn drop(&mut self) {} }
const A: &i32 = &{ &N(7) }.0;
const B: &N = &*{ &N(7) };
fn main() {
    println!("{A} {}", B.0);
}
