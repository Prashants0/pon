// A conditional whole move through a box affects how the array is dropped at a join.
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn f(k: i32) {
    let v = Box::new([D(1), D(2), D(3), D(4)]);
    if k == 0 { let [_, x, _, _] = *v; return; }
    if k == 1 { drop(*v); }
}
fn main() { f(2); }
