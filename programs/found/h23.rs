// a: len() of a hand-written ExactSizeIterator without size_hint: Rust panics.
// rustc 1.100.1: exit 101: thread 'main' (25610649) panicked at /rustc/20ddd01716a87c0fcf06ae4752d85a4abc15bcdf/library/core/src/iter/traits/exact_size.rs:122:9: assertion `left == right` failed; -O: exit 101: thread 'main' (25610748) panicked at /rustc/20ddd01716a87c0fcf06ae4752d85a4abc15bcdf/library/core/src/iter/traits/exact_size.rs:122:9: assertion `left == right` failed
// Tovi: prints `0`
// Place: std.tovi `ExactSizeIterator::len` does not compare the two bounds.
struct I;
impl Iterator for I { type Item = i32; fn next(&mut self) -> Option<i32> { None } }
impl ExactSizeIterator for I {}
fn main() { println!("{}", I.len()); }
