use std::fmt::{self, Debug, Formatter};
struct A { text: String, at: usize, end: usize, v: Vec<u8> }
impl Debug for A { fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result { f.debug_tuple("D").field(&&self.text[self.at..self.end]).field(&&self.v[self.at..self.end]).finish() } }
fn main() { let a = A { text: "hello".to_string(), at: 1, end: 3, v: vec![1, 2, 3, 4] }; println!("{a:?}"); let x: &dyn Debug = &&a.text[1..3]; println!("{x:?}"); let y = &a.text[1..]; let z: &dyn Debug = &y; println!("{z:?}"); }
