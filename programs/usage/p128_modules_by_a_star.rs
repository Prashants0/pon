use std::collections::*;
use std::sync::*;
mod m { pub use std::collections::hash_map; }
mod f { use std::*; pub fn go() -> collections::HashMap<u8, fmt::Error> { let mut m = collections::HashMap::new(); m.insert(1, fmt::Error); m } }
fn hash_set() -> i32 { 4 }
fn main() {
    let mut m = HashMap::new();
    if let hash_map::Entry::Vacant(e) = m.entry(1) { e.insert(2); }
    let mut b: BTreeMap<i32, i32> = BTreeMap::new();
    match b.entry(3) { btree_map::Entry::Vacant(v) => { v.insert(4); } btree_map::Entry::Occupied(_) => {} }
    println!("{m:?} {b:?} {:?} {}", f::go(), hash_set());
    let i: hash_map::IntoIter<i32, i32> = m.into_iter(); println!("{}", i.len());
    let q: m::hash_map::HashMap<i32, i32> = Default::default(); println!("{}", q.len());
    let a = HashSet::from([1, 2, 3]); let c = HashSet::from([3, 4]);
    println!("{:?} {:?} {:?} {:?}", a.union(&c).size_hint(), a.difference(&c).size_hint(), a.intersection(&c).size_hint(), a.symmetric_difference(&c).size_hint());
}
