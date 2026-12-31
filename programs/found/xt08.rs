// medium: other order of calls of the program | crates/tovi_front/src/collections.tovi HashMap::get_disjoint_mut
// xs16 repaired only half: hashbrown makes all hashes first (build_hashes_inner) and compares afterwards; Tovi hashes and compares key by key. Repair: a loop that fills `hashes`, then one with `seek`.
// rustc: hash0 
// rustc: hash1 eq [Some(1)]
// rustc: hash1 hash2 eq eq
// Tovi 135b11480: hash0
// Tovi 135b11480: hash1 eq [Some(1)]
// Tovi 135b11480: hash1 eq hash2 eq
use std::{collections::HashMap, hash::{Hash, Hasher}};
struct Q(u8); impl PartialEq for Q { fn eq(&self, _: &Q) -> bool { print!("eq "); true } } impl Eq for Q {} impl Hash for Q { fn hash<H: Hasher>(&self, _: &mut H) { print!("hash{} ", self.0); } }
fn main() { let mut m = HashMap::from([(Q(0), 1)]); println!(); println!("{:?}", m.get_disjoint_mut([&Q(1)])); m.get_disjoint_mut([&Q(1), &Q(2)]); }
