use std::mem::{ManuallyDrop, MaybeUninit};
struct W<'a>(&'a String); impl<'a> Drop for W<'a> { fn drop(&mut self) { println!("{}", self.0) } }
fn main() {
    let m; let u; let s = String::from("a");
    m = ManuallyDrop::new(W(&s)); u = MaybeUninit::new(W(&s));
    println!("{}", m.0); let _ = &u;
}
