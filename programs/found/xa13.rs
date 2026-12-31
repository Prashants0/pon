// Fault (Low, NEW in group B; same class as yl04): size hints of `escape_ascii()` and `split_ascii_whitespace()` differ from Rust.
// Place: crates/tovi_front/src/std.tovi:2519 (EscapeAscii) and 3926 (SplitAsciiWhitespace has no `size_hint`).
// Cure: give Rust's numbers. split_ascii_whitespace: (0, Some(length + 1)) seen for "a b c" and "". escape_ascii: Rust gives (0, None) before the first step.
// How to see it: rustc `(0, None) (1, None)` and `(0, Some(6)) (0, Some(1))`; Tovi `(3, Some(12)) (2, Some(5))` and `(0, None) (0, None)`.
fn main() {
    let mut e = b"a\nb".escape_ascii();
    print!("{:?} ", e.size_hint());
    e.next(); e.next();
    println!("{:?}", e.size_hint());
    println!("{:?} {:?}", "a b c".split_ascii_whitespace().size_hint(), "".split_ascii_whitespace().size_hint());
}
