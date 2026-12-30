// Maps and sets with a hasher of the program: found, changed and walked in the order that rustc has.
use std::collections::hash_map::{Entry, RandomState, DefaultHasher};
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::{BuildHasher, BuildHasherDefault, Hash, Hasher};
#[derive(Default)]
pub struct FxHasher { hash: usize }
impl Hasher for FxHasher {
    fn write(&mut self, bytes: &[u8]) { for b in bytes { self.write_u8(*b) } }
    fn write_u8(&mut self, i: u8) { self.write_usize(i as usize) }
    fn write_u32(&mut self, i: u32) { self.write_usize(i as usize) }
    fn write_u64(&mut self, i: u64) { self.write_usize(i as usize) }
    fn write_usize(&mut self, i: usize) { self.hash = (self.hash.rotate_left(5) ^ i).wrapping_mul(0x517cc1b727220a95); }
    fn finish(&self) -> u64 { self.hash as u64 }
}
type FxBuild = BuildHasherDefault<FxHasher>;
type FxMap<K, V> = HashMap<K, V, FxBuild>;
type FxSet<T> = HashSet<T, FxBuild>;
trait Size { fn size(&self) -> usize; }
impl<K, V> Size for HashMap<K, V> { fn size(&self) -> usize { self.len() } }
struct Graph { edges: FxMap<u32, Vec<u32>>, seen: FxSet<u32> }
impl Graph {
    fn new() -> Self { Graph { edges: FxMap::default(), seen: FxSet::default() } }
    fn walk(&mut self, at: u32, out: &mut Vec<u32>) { if !self.seen.insert(at) { return } out.push(at); for n in self.edges.get(&at).cloned().unwrap_or_default() { self.walk(n, out) } }
}
fn count<K: Hash + Eq + Clone, S: BuildHasher + Default>(all: &[K]) -> HashMap<K, usize, S> { let mut m = HashMap::with_hasher(S::default()); for k in all { *m.entry(k.clone()).or_insert(0) += 1 } m }
fn sorted<K: Ord + Clone, V: Clone, S>(m: &HashMap<K, V, S>) -> Vec<(K, V)> { let mut v: Vec<_> = m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(); v.sort_by(|a, b| a.0.cmp(&b.0)); v }
fn show<K: Debug, V: Debug, S: BuildHasher>(m: &HashMap<K, V, S>) { println!("{m:#?}") }
fn main() {
    let mut g = Graph::new();
    for (a, b) in [(1, 2), (2, 3), (1, 4), (4, 1), (3, 5)] { g.edges.entry(a).or_default().push(b) }
    let mut out = vec![]; g.walk(1, &mut out); println!("{out:?} {:?}", g.seen);
    let words: Vec<&str> = "a b a c b a".split(' ').collect();
    show(&count::<_, FxBuild>(&words));
    println!("{:?}", sorted(&count::<_, RandomState>(&words)));
    let m: HashMap<&str, i32> = HashMap::from([("x", 1)]); println!("{}", m.size());
    let s = RandomState::new(); println!("{}", s.hash_one("a") == s.hash_one("a"));
    let mut m = HashMap::with_hasher(s); m.insert(1, 'a'); println!("{m:?} {}", m.hasher().hash_one(1) == m.hasher().hash_one(1));
    let mut m: HashMap<String, i32, BuildHasherDefault<DefaultHasher>> = HashMap::default();
    for i in 0..9 { m.insert(format!("k{i}"), i); } println!("{m:?}");
    if let Entry::Occupied(mut e) = m.entry("k3".into()) { *e.get_mut() += 40; } println!("{:?} {}", m.get("k3"), m["k4"]);
    let e: FxMap<i32, i32> = (0..5).map(|i| (i, i * i)).collect(); println!("{e:?}");
    let f: FxSet<char> = "hello".chars().collect(); let h: FxSet<char> = "world".chars().collect();
    println!("{:?} {:?} {:?}", &f & &h, &f | &h, f.is_disjoint(&h));
    let mut hs = FxBuild::default().build_hasher(); (1u32, "ab").hash(&mut hs); println!("{:x}", hs.finish());
    println!("{:?}", FxBuild::new());
    drops::go();
}
mod drops {
    use std::collections::*; use std::hash::*;
    struct H(u64); struct B; impl BuildHasher for B { type Hasher = H; fn build_hasher(&self) -> H { H(1) } }
    impl Hasher for H { fn finish(&self) -> u64 { self.0 } fn write(&mut self, b: &[u8]) { for x in b { self.0 = self.0 * 3 + *x as u64; } } }
    struct D(u32); impl Drop for D { fn drop(&mut self) { println!("drop {}", self.0) } }
    struct Bag { m: HashMap<u8, D, B> }
    pub fn go() {
        let mut b = Bag { m: HashMap::with_hasher(B) };
        for i in 0..5 { b.m.insert(i, D(i as u32)); }
        b.m.insert(2, D(20)); println!("inserted"); b.m.remove(&1); println!("removed");
        println!("{:?}", b.m.keys().collect::<Vec<_>>());
        let s = HashSet::<i32, B>::with_hasher(B); println!("{} {:?}", s.len(), s);
        b.m.retain(|k, _| k % 2 == 0); println!("retained");
        for (k, d) in b.m.drain() { println!("{k} {}", d.0) } println!("end");
    }
}
