// d: false follow-up errors: the result of an unknown method is itself unknown, and a method on it is looked up in `Iterator`:
// besides "`S` has no method `size`" Tovi reports "`min` is a function of the traits `Ord` and `Iterator`".
// rustc 1.100.1: refuses, only the two E0599 for `size` (after a rename to `width` this is what an agent sees)
struct S { w: u16 }
impl S { fn width(&self) -> u16 { self.w } fn some(&self) -> Option<u16> { Some(self.w) } }
fn main() {
    let s = S { w: 3 };
    println!("{}", s.size().min(4));
    let m = s.size();
    println!("{}", m.max(1) + s.width());
    println!("{:?}", s.some());
}
