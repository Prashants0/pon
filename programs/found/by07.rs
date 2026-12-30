// Refused: `as_mut` on an array.
trait Q { fn as_mut(&self) -> i32 { 99 } }
impl Q for [i32; 2] {}
fn main() {
    let mut x = [5, 6];
    println!("{:?}", (&mut x).as_mut());
}
