// `as_mut` of a `Box` and of a trait of the program.
trait Q { fn as_mut(&mut self) -> i32 { 99 } }
impl Q for Box<i32> {}
fn main() {
    let mut b = Box::new(5);
    println!("{}", b.as_mut());
}
