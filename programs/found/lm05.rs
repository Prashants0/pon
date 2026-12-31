// Both debug and release: rustc prints "true 7", Tovi took the methods of the slice and of `str`: those of a trait on the `Vec` or `String` itself come before them.
trait Ext { fn is_sorted(&self) -> bool { true } fn find(&self, _: char) -> Option<usize> { Some(7) } }
impl Ext for Vec<i32> {}
impl Ext for String {}
fn main() {
    let v = vec![2, 1];
    let s = String::from("abc");
    println!("{} {}", v.is_sorted(), s.find('b').unwrap());
}
