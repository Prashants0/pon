// Fault (Low): `clone_from` of Reverse and RefCell makes a new value and drops the old one; Rust calls `clone_from` of what is
// inside. Debug and release. New with aa67343a (before, `clone_from` was refused).
// Place: crates/tovi_front/src/std.tovi and shared.tovi: the impls of Clone for Reverse and RefCell have no `clone_from` of their own.
// How to see it: tovi run --no-daemon yi03.rs
// expected (rustc): from 2 / from 4      got: clone 2 / drop 1 / clone 4 / drop 3
use std::cell::RefCell;
use std::cmp::Reverse;
struct T(i32);
impl Clone for T {
    fn clone(&self) -> T { println!("clone {}", self.0); T(self.0) }
    fn clone_from(&mut self, o: &T) { println!("from {}", o.0); self.0 = o.0; }
}
impl Drop for T {
    fn drop(&mut self) { println!("drop {}", self.0); }
}
fn main() {
    let (b, d) = (Reverse(T(2)), RefCell::new(T(4)));
    let mut a = Reverse(T(1));
    a.clone_from(&b);
    let mut c = RefCell::new(T(3));
    c.clone_from(&d);
    println!("end");
}
