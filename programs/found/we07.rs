struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn d(n: i32) -> D { D(n) }
fn a() { let mut v = [d(1), d(2), d(3)]; let [x, ..] = v; v = [d(4), d(5), d(6)]; print!("| "); }
fn b() { let mut v = ([d(1), d(2), d(3)], d(7)); let ([x, ..], _) = v; v = ([d(4), d(5), d(6)], d(8)); print!("| "); }
fn c() { let mut v = ([d(1), d(2), d(3)], d(7)); let y = v.1; let ([x, ..], _) = v; v = ([d(4), d(5), d(6)], d(8)); print!("| "); }
fn e() { let mut v = ([d(1), d(2), d(3)], d(7)); let y = v.1; let [x, ..] = v.0; v = ([d(4), d(5), d(6)], d(8)); print!("| "); }
fn f() { let mut v = ([d(1), d(2), d(3)], d(7)); let ([x, ..], y) = v; v = ([d(4), d(5), d(6)], d(8)); print!("| "); }
fn g() { let mut v = ([d(1), d(2), d(3)], d(7)); match v.1 { z => { print!("m "); } } let ([x, ..], _) = v; v = ([d(4), d(5), d(6)], d(8)); print!("| "); }
fn h(k: bool) { let mut v = ([d(1), d(2), d(3)], d(7)); if k { let y = v.1; return } let ([x, ..], _) = v; v = ([d(4), d(5), d(6)], d(8)); print!("| "); }
fn i(k: bool) { let mut v = ([d(1), d(2), d(3)], d(7)); let ([x, ..], _) = v; { v = ([d(4), d(5), d(6)], d(8)); if k { let [p, _, q] = v.0; return } } print!("| "); }
fn main() { a(); println!(); b(); println!(); c(); println!(); e(); println!(); f(); println!(); g(); println!(); h(false); println!(); h(true); println!(); i(false); println!(); i(true); println!(); }
