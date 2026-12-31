// Fault (Medium, not new: tovi67 has it too; the rest of zb03): an array taken apart in a `Box` keeps the old order.
// Place: crates/tovi_front/src/lower/choose.rs split_choice: `s.part == BEHIND` and `n.b == BOXED` give up.
// rustc: "2 | 3 1 ".  Tovi: "2 | 1 3 ".
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn f() { let a = Box::new([D(1), D(2), D(3)]); let [_, x, _] = *a; drop(x); print!("| "); }
fn main() { f(); println!(); }
