// rustc: drops 101 (the copy already made), 1, 3. Tovi 03c6e6b3 (and d5a445be): both modes: derived Clone, the field already copied is never dropped. 569e96ca runs no drops on a panic, so not there.
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } } impl Clone for G { fn clone(&self) -> G { println!("clone {}", self.0); if self.0 == 3 { panic!("clone"); } G(self.0 + 100) } }
#[derive(Clone)] struct S { a: G, b: G }
fn main() { let v = S { a: G(1), b: G(3) }; let w = v.clone(); println!("{}", w.a.0 + w.b.0); }
