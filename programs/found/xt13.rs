// serious: other order of drops; old, also in tovi74, not of this branch | crates/tovi_front/src/collections.tovi:206 free_tree
// A BTreeMap that goes away drops in Rust k0 v0 k1 v1 .. in the order of the keys. Tovi drops all keys of a node, then all values, and what stands in inner nodes last. Seen already with two entries where key and value both print. Repair: go through it as into_iter does if something in it is loud (needs_drop).
// rustc: k0 v0 k1 v1 k2 v2 
// rustc: v0 v1 v2 v3 v4 v5 v6 v7 v8 v9 v10 v11 v12 v13
// Tovi 135b11480: k0 k1 k2 v0 v1 v2
// Tovi 135b11480: v0 v1 v2 v3 v4 v5 v6 v7 v8 v9 v11 v12 v13 v10
use std::collections::BTreeMap;
struct D(&'static str, u8); impl Drop for D { fn drop(&mut self) { print!("{}{} ", self.0, self.1); } }
impl PartialEq for D { fn eq(&self, o: &D) -> bool { self.1 == o.1 } } impl Eq for D {} impl PartialOrd for D { fn partial_cmp(&self, o: &D) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } } impl Ord for D { fn cmp(&self, o: &D) -> std::cmp::Ordering { self.1.cmp(&o.1) } }
fn main() { let mut m = BTreeMap::new(); for i in 0..3 { m.insert(D("k", i), D("v", i)); } drop(m); println!(); let mut m = BTreeMap::new(); for i in 0..14 { m.insert(i, D("v", i)); } drop(m); println!(); }
