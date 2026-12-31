// rustc: drops 2, 3, 1. Tovi 03c6e6b3 (and d5a445be): both modes: 2, 1, 3. 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn main() { let v = vec![vec![G(1), G(2)], vec![G(3)]]; let w: Vec<G> = v.into_iter().flatten().map(|g| { if g.0 == 2 { panic!("x"); } g }).collect(); println!("{}", w.len()); }
