// Refused: `as_mut` on a `&mut String`.
trait Q { fn as_mut(&self) -> i32 { 99 } }
impl Q for String {}
fn main() {
    let mut v = String::from("hi");
    let x = &mut v;
    let _ = x.as_mut();
}
