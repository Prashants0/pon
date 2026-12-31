// rustc: index out of bounds, exit 101, no output. Tovi 03c6e6b3 (and d5a445be): --release: 'drop 2', a value that was never made (a failed index check instead of a call). 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn read(v: &[i32], i: usize) -> i32 { v[i] }
fn go(v: &[i32], i: usize) { let x = v[i]; let _g = G(x); println!("got {}", read(v, 0)); }
fn main() { go(&[1, 2], std::env::args().count() + 1); }
