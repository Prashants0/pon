// rustc: exit 101, no output. Tovi 03c6e6b3 (and d5a445be): --release: drops `_g`, which was never made ('drop 5'); debug right by luck. 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn check(k: usize) { if k == 1 { panic!("check"); } }
fn work() { println!("work"); }
fn go(k: usize) { check(k); let _g = G(5); work(); }
fn main() { go(std::env::args().count()); }
