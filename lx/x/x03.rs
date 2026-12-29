struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn d(n: i32) -> D { D(n) }
fn it(n: i32) -> [D; 3] { [d(n), d(n + 1), d(n + 2)] }
struct B { v: Box<[D; 3]>, o: Option<[D; 3]> }
fn a(k: u32) { let b = B { v: Box::new(it(1)), o: Some(it(4)) }; let [_, x, _] = *b.v; if let Some([y, ..]) = b.o { if k & 1 == 1 { return } print!("y "); } else { print!("n "); } print!("| "); }
fn b(k: u32) { let mut b = Box::new(it(1)); for i in 0..3 { let [x, ..] = *b; b = Box::new(it(10 * i + 10)); if k == i as u32 { break } let [.., z] = *b; *b = it(10 * i + 20); let q = b; b = Box::new(it(10 * i + 50)); let [_, m, _] = *q; } print!("| "); }
fn c(k: u32) { let v = it(1); let Some(n) = (if k & 1 == 1 { None } else { let [x, ..] = v; Some(x) }) else { print!("e "); return }; let w = it(10); let [a, b @ ..] = w; let [_, c] = b; print!("| "); }
fn e(k: u32) { let v = [it(1), it(4), it(7)]; let [[a, ..], _, [.., b]] = v; let c = { let [_, m, _] = v; if k & 2 == 2 { let [.., q] = m; q } else { d(99) } }; print!("| "); }
fn main() { for k in 0..4 { a(k); println!(); b(k); println!(); c(k); println!(); e(k); println!(); } }
