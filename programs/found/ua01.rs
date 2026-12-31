// WRONG: f6080dc in both modes panics "unexpected hint" (101).
// rustc --edition 2024 -O and tovi31 --release print [7] (0).
// Vec::extend asks before next even with spare room. Rust consults the
// lower bound after obtaining an item when it needs more room.
// The precise call count is a library detail, observable here.
struct One(bool);
impl Iterator for One {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        if self.0 { return None; }
        self.0 = true;
        Some(7)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        panic!("unexpected hint")
    }
}
fn main() {
    let mut v = Vec::with_capacity(2);
    v.extend(One(false));
    println!("{:?}", v);
}
