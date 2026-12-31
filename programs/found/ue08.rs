// rustc: drops 7, 1, exit 101. Tovi 03c6e6b3 (and d5a445be): both modes: drops 7 a second time and aborts (exit 134). 569e96ca runs no drops on a panic, so not there.
use std::collections::HashMap;
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); if self.0 == 7 { panic!("in drop"); } } }
fn main() { let _o = G(1); let mut m = HashMap::new(); m.insert(1, G(7)); m.clear(); println!("not here"); }
