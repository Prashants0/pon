// rustc: drops 1, 0, 2, 3, 4. Tovi 03c6e6b3 (and d5a445be): both modes: 1, 3, 4, 0, 2. 569e96ca runs no drops on a panic, so not there.
use std::collections::BTreeMap;
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn main() { let mut m = BTreeMap::new(); for i in 0..5 { m.insert(i, G(i)); } m.retain(|k, _| { if *k == 3 { panic!("x"); } k % 2 == 0 }); }
