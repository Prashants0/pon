struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn d(n: i32) -> D { D(n) }
fn a(k: u32) { let mut v = [d(4), d(5), d(6)]; if k & 1 == 1 { let [.., x] = v; return } let [y, z, _] = v; print!("| "); }
fn b(k: u32) { let v = [d(1), d(2), d(3)]; match v { [_, _, x] => { print!("m "); } } if k & 1 == 0 { let [y @ .., _] = v; return } print!("| "); }
fn c(k: u32) { let v = [Some(d(5)), Some(d(6)), None]; let [_, x, Some(y)] = v else { return }; let [z, _, _] = v; print!("| "); }
fn e(k: u32) { let v = [d(7), d(8), d(9)]; if k & 2 == 2 { let [.., x] = v; return } match v { [x, ..] if k & 1 == 1 => { print!("m "); } y => { print!("n "); } } print!("| "); }
fn f(k: u32) { let v = [(d(1), d(2)), (d(3), d(4)), (d(5), d(6))]; if k & 1 == 0 { let [_, _, (_, x)] = v; return } let [_, (y, _), _] = v; print!("| "); }
fn g(k: u32) { let v = [d(1), d(2), d(3)]; if k & 1 == 0 { let [_, x, y] = v; return } if k & 2 == 0 { let [z, _, _] = v; } print!("| "); }
fn h(k: u32) { let mut v = [d(10), d(11), d(12)]; if k & 2 == 0 { let [x, ..] = v; return } let [.., y] = v; print!("| "); }
fn i(k: u32) { let v = [d(1), d(2), d(3)]; if k & 1 == 1 { let [x, ..] = v; return } let [.., _] = v; print!("| "); }
fn main() { for k in 0..4 { a(k); println!(); b(k); println!(); c(k); println!(); e(k); println!(); f(k); println!(); g(k); println!(); h(k); println!(); i(k); println!(); } }
