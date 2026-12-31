// rustc: drops 2, 7, 9, 9, 3, 1, exit 101. Tovi 03c6e6b3 (and d5a445be): --release: drops 7 a second time and aborts (exit 134); debug right. 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); if self.0 == 7 { panic!("in drop"); } } }
fn main() { let _o = G(1); let mut v = vec![G(2), G(7), G(3)]; v.fill_with(|| G(9)); println!("not here"); }
