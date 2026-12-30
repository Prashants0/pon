// Drop order after moving an element through two temporary boxes.
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn main() {
    match **Box::new(Box::new([D(1), D(2), D(3), D(4)])) {
        [_, x, _, _] if true => drop(x),
        _ => (),
    }
}
