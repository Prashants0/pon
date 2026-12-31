// rustc: 'drop 0', 1, 2, 9, exit 101. Tovi 03c6e6b3 (and d5a445be): debug: goes on with an endless row of drops of garbage, then crashes; --release right by luck. 569e96ca runs no drops on a panic, so not there.
use std::collections::BTreeMap;
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn at(x: i32) -> G { if x == 3 { panic!("x"); } G(x) }
fn main() { let _o = G(9); let _m: BTreeMap<i32, G> = (0..5).map(|x| (x, at(x))).collect(); }
