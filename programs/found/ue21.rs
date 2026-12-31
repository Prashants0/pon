// rustc: drops 2, 7, 3, 1, exit 101. Tovi 03c6e6b3 (and d5a445be): both modes: VecDeque::clear drops 2 and 7 a second time and aborts (exit 134). 569e96ca runs no drops on a panic, so not there.
use std::collections::VecDeque;
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); if self.0 == 7 { panic!("in drop"); } } }
fn main() { let _o = G(1); let mut v: VecDeque<G> = VecDeque::new(); for i in [2, 7, 3] { v.push_back(G(i)); } v.clear(); println!("not here"); }
