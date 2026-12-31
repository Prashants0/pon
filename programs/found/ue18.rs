// rustc: drops 2, 7, 3, 1. Tovi 03c6e6b3 (and d5a445be): both modes: 2, 7, 4, 1. 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); if self.0 == 7 { panic!("in drop"); } } }
fn main() { let _o = G(1); let v = vec![G(2), G(7), G(3), G(4)]; let l = v.into_iter().last(); println!("not here"); drop(l); }
