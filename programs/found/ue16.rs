// rustc: drops 3, 4, 1, 2. Tovi 03c6e6b3 (and d5a445be): both modes: 3, 1, 2, 4 (the source goes before the unfinished result in Rust). 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn main() { let mut v = vec![G(1), G(2), G(3), G(4)]; let w: Vec<G> = v.drain(..).map(|g| { if g.0 == 3 { panic!("x"); } g }).collect(); println!("{}", w.len()); }
