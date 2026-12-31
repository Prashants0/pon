// Fault (Medium, order only, more examples for wc03/we07): two patterns take parts of the same array on two ways, or one after the
// other. 4126ab8c had such functions RIGHT, b89b76ff has them wrong; no drop is lost or doubled.
// (Over random functions the new version is still much better; see the report.)
// Place: crates/tovi_front/src/lower/own.rs / choose.rs: the pieces of patterns that this way does not pass are not known.
// How to see it: build and run.
// rustc:    6 5 4 / m 3 | 2 1 / 10 12 11 / c 10 12 11 | 34 33 32
// Tovi:      6 4 5 / m 3 | 1 2 / 10 11 12 / c 10 11 12 | 34 32 33
struct D(i32); impl Drop for D { fn drop(&mut self) { print!("{} ", self.0); } } fn d(n: i32) -> D { D(n) }
fn a(k: u32) { let v = [d(4), d(5), d(6)]; if k == 1 { let [.., x] = v; return } let [y, z, _] = v; print!("| "); }
fn b(k: u32) { let v = [d(1), d(2), d(3)]; match v { [_, _, x] => { print!("m "); } } if k == 0 { let [y @ .., _] = v; return } print!("| "); }
fn c(k: u32) { let v = [d(10), d(11), d(12)]; if k == 0 { let [x, ..] = v; return } let [.., y] = v; print!("| "); }
fn e() { let mut n = 0; loop { let v = [d(10 + n), d(11 + n), d(12 + n)]; n += 22; if n < 30 { let [y, ..] = v; print!("c "); continue } let [.., z] = v; print!("| "); break } }
fn main() { a(1); print!("/ "); b(1); print!("/ "); c(0); print!("/ "); e(); println!(); }
