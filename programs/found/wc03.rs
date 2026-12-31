// Fault (Medium, not new: tovi67 has it too): the order of drops of an array that patterns take apart is still not rustc's when more than
// one place of the function matters. rustc cuts the array at every element that is moved ANYWHERE in the function, also later or in a way
// not taken, and all early `return`s (and `break`s of a loop) share one chain of drops, where ways with and without a move meet.
// Tovi knows only the patterns it has passed (split_choice), and an assignment in one branch forgets the plan of the other.
// Found by random functions: 75 of 910 very dense ones (multi/wc/dense.py). Never a wrong number, only the order.
// Place: crates/tovi_front/src/lower/choose.rs split_choice, own.rs drop_planned (`What::Value` again, for the way that did not assign too).
// rustc: "3 1 x2 4 2 6 5 | 3 2 1 | 2 3 1 | 2 3 x1 1 8 9 7 | 5 4"
// Tovi:   "3 1 x2 4 2 5 6 | 1 2 3 | 2 3 1 | 2 3 x1 1 7 8 9 | 5 4"
// tovi67: "1 3 x2 4 2 5 6 | 1 2 3 | 2 1 3 | 2 3 x1 1 7 8 9 | 4 5"
struct D(i32);
impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } }
fn a() { let mut a = [D(1), D(2), D(3)]; let [_, x, _] = a; a = [D(4), D(5), D(6)]; print!("x{} ", x.0); let [y, ..] = a; drop(y); }
fn b(k: i32) { let a = [D(1), D(2), D(3)]; if k == 0 { return; } let [_, _x, _] = a; if k == 1 { return; } print!("e "); }
fn c(k: bool) { let mut a = [D(1), D(2), D(3)]; let [x, ..] = a; if k { a = [D(7), D(8), D(9)]; } print!("x{} ", x.0); }
fn d() -> Option<()> { let o = [Some(D(4)), Some(D(5)), None]; let [x, y, Some(z)] = o else { return None }; if z.0 == 1 { return None } drop((x, y)); None }
fn main() { a(); print!("| "); b(0); print!("| "); b(1); print!("| "); c(true); print!("| "); d(); println!(); }
