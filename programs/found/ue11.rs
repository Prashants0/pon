// rustc: 'clone 3', 'drop 3'. Tovi 03c6e6b3 (and d5a445be): both modes: the value of `vec![value; n]` is never dropped. 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } } impl Clone for G { fn clone(&self) -> G { println!("clone {}", self.0); if self.0 == 3 { panic!("clone"); } G(self.0 + 100) } }
fn main() { let v = vec![G(3); 4]; println!("{}", v.len()); }
