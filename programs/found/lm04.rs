// Both debug and release: rustc prints "5 0", Tovi took the methods of the trait: a method of the type itself that takes `self` or, for a `&mut` receiver, `&mut self`, goes first.
trait Ext { fn abs(&self) -> i32 { 99 } fn clear(&self) {} }
impl Ext for i32 {}
impl Ext for std::collections::VecDeque<i32> {}
fn main() {
    let x: i32 = -5;
    let mut d = std::collections::VecDeque::from([1, 2]);
    let r = &mut d;
    r.clear();
    println!("{} {}", x.abs(), d.len());
}
