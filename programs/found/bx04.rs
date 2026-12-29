// A move on a loop back edge affects array drop order at the next assignment.
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn f(take: bool) {
    let mut a = [D(1), D(2)];
    for _ in 0..1 {
        a = [D(3), D(4)];
        if take { let [_, x] = a; continue; }
    }
}
fn main() { f(false); }
