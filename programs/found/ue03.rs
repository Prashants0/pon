// rustc: exit 101, no output. Tovi 03c6e6b3 (and d5a445be): --release: drops a vector that was never made: 'drop 3', then a bad free, exit 134 (SIGABRT). 569e96ca runs no drops on a panic, so not there.
struct B(Vec<i32>); impl Drop for B { fn drop(&mut self) { println!("drop {}", self.0.len()); } }
fn check(k: usize) { if k == 1 { panic!("check"); } }
fn work() { println!("work"); }
fn go(k: usize) { check(k); let _g = B(vec![1, 2, 3]); work(); }
fn main() { go(std::env::args().count()); }
