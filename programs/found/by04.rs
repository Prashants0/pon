// Refused: a `Weak` of a value that is used late.
use std::rc::Rc;
fn main() {
    let w;
    let mut v = vec![1];
    w = { let r = Rc::new(v.splice(.., 1..3)); Rc::downgrade(&r) };
    println!("{}", w.strong_count());
}
