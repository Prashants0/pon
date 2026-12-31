// Fault (Low, NEW in group B): `strip_prefix`/`strip_suffix` of slices compare with the sides exchanged, so a PartialEq that is not symmetric (or prints) gives another result.
// Place: crates/tovi_front/src/std.tovi:2694 and 2695 (`starts_with`/`ends_with` have the needle on the left, which is right for those two).
// Cure: compare the slice's own part with the prefix: `self.len() >= n && self[..n] == *prefix`, the same at the end for the suffix.
// How to see it: rustc `1?1 2?5 Some([A(3)])` and `2?2 3?9 Some([A(1)])`; Tovi `1?1 5?2 None` and `2?2 9?3 None`.
#[derive(Debug)]
struct A(i32);
impl PartialEq for A { fn eq(&self, o: &A) -> bool { print!("{}?{} ", self.0, o.0); self.0 <= o.0 } }
fn main() {
    let v = [A(1), A(2), A(3)];
    println!("{:?}", v.strip_prefix(&[A(1), A(5)]));
    println!("{:?}", v.strip_suffix(&[A(2), A(9)]));
}
