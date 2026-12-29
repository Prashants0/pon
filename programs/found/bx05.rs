// Drop order of bindings after a rest pattern.
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn main() {
    let [a @ .., b, c] = [D(1), D(2), D(3)];
}
