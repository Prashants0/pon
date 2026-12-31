// rustc: drops 2, 7, 3, 1, exit 101. Tovi 03c6e6b3 (and d5a445be): both modes: drops 2 and 7 a second time and aborts (exit 134). 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); if self.0 == 7 { panic!("in drop"); } } }
fn main() { let _o = G(1); let mut v = vec![G(2), G(7), G(3)]; v.clear(); println!("not here"); }
