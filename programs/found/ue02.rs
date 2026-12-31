// rustc: 'drop 3', exit 101. Tovi 03c6e6b3 (and d5a445be): debug: no drop at all; --release: 'drop' with a garbage number. 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn fail() -> G { panic!("stop") }
fn set(g: &mut G) { *g = fail(); }
fn main() { let mut g = G(3); set(&mut g); }
