// rustc: 'drop 50', 1, 2, exit 101. Tovi 03c6e6b3 (and d5a445be): debug: order 1, 2, 50; --release: garbage drops, then a crash (exit 138). 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
struct It(i32, G); impl Iterator for It { type Item = G; fn next(&mut self) -> Option<G> { self.0 += 1; if self.0 == 3 { panic!("next"); } Some(G(self.0)) } }
fn main() { let v: Vec<G> = It(0, G(50)).collect(); println!("{}", v.len()); }
