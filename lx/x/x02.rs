struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn d(n: i32) -> D { D(n) }
fn it(n: i32) -> [D; 3] { [d(n), d(n + 1), d(n + 2)] }
fn a(k: u32) { let mut n = 0; let v = it(1); let [_, x, _] = v; loop { let v = it(10 + n); n += 10; if n < 30 { let [y, ..] = v; print!("c "); continue } let [.., z] = v; if k & 1 == 1 { break } print!("q "); break } print!("| "); }
fn b(k: u32) -> Option<D> { let v = (it(1), it(4)); let [x, ..] = v.0; let r = (|| { let w = it(20); let [_, y, _] = w; let q = if k & 1 == 1 { None } else { Some(d(30)) }; let z = q?; let c = move || { let [_, a, _] = it(40); let _k = z; a }; Some(c()) })()?; let w = v.1; let [_, s, _] = w; print!("| "); Some(r) }
fn c(k: u32) { let v = it(1); let w = 'o: { let [x, ..] = v; let v = it(20); if k & 1 == 1 { break 'o x } let [.., y] = v; if k & 2 == 2 { break 'o y } d(50) }; print!("| "); }
fn main() { for k in 0..4 { a(k); println!(); let r = b(k); print!("r "); drop(r); println!(); c(k); println!(); } }
