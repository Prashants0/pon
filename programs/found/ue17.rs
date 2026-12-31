// rustc: drops key, value, key, value: 0, 10, 1, 11, 2, 12 (no panic at all). Tovi, both modes: 0, 1, 2, 10, 11, 12. 569e96ca does it too.
use std::collections::BTreeMap;
struct G(i32); impl Drop for G { fn drop(&mut self) { println!("drop {}", self.0); } }
fn main() { let mut m = BTreeMap::new(); for i in 0..3 { m.insert(G(i), G(i + 10)); } }
impl PartialEq for G { fn eq(&self, o: &G) -> bool { self.0 == o.0 } } impl Eq for G {} impl PartialOrd for G { fn partial_cmp(&self, o: &G) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } } impl Ord for G { fn cmp(&self, o: &G) -> std::cmp::Ordering { self.0.cmp(&o.0) } }
