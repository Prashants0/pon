// What a program sees of a hasher of its own: when it is cloned and dropped, and which way a map takes that has one.
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hash, Hasher};

struct Sum(u64);
impl Hasher for Sum {
    fn finish(&self) -> u64 { self.0.wrapping_mul(0x9E37_79B9_7F4A_7C15) }
    fn write(&mut self, bytes: &[u8]) { for b in bytes { self.0 = self.0.rotate_left(5) ^ *b as u64 } }
}
struct Loud(&'static str, u32);
impl BuildHasher for Loud {
    type Hasher = Sum;
    fn build_hasher(&self) -> Sum { Sum(self.1 as u64) }
}
impl Clone for Loud { fn clone(&self) -> Loud { println!("clone hasher {}", self.0); Loud(self.0, self.1) } }
impl Drop for Loud { fn drop(&mut self) { println!("drop hasher {}", self.0) } }
impl Default for Loud { fn default() -> Loud { println!("new hasher"); Loud("default", 7) } }
#[derive(PartialEq, Eq, Debug)]
struct Key(u32);
impl Hash for Key { fn hash<H: Hasher>(&self, state: &mut H) { print!("<{}>", self.0); self.0.hash(state) } }
impl Clone for Key { fn clone(&self) -> Key { println!("clone key {}", self.0); Key(self.0) } }
impl Drop for Key { fn drop(&mut self) { print!("(-{})", self.0) } }

fn fill<S: BuildHasher>(map: &mut HashMap<Key, u32, S>, n: u32) {
    for i in 0..n { *map.entry(Key(i * 7 % 31)).or_insert(i) += 1 }
    println!(" {} entries", map.len());
}
fn looks<S: BuildHasher>(map: &mut HashMap<Key, u32, S>) {
    if let Entry::Vacant(e) = map.entry(Key(100)) { println!(" vacant {:?}", e.key()) }
    println!(" after a vacant entry that nobody used: {}", map.len());
    match map.entry(Key(100)) { Entry::Vacant(e) => { let mut o = e.insert_entry(5); *o.get_mut() += 1; print!(" {:?}", o.key()); println!(" {}", o.remove()) } Entry::Occupied(_) => println!("?") }
    match map.entry(Key(7)) { Entry::Occupied(mut e) => { println!(" had {}", e.insert(70)); println!(" {:?}", e.remove_entry()) } Entry::Vacant(_) => println!(" none") }
    println!(" {:?}", map.get(&Key(14)));
    println!(" {:?}", map.remove(&Key(14)));
    println!(" {}", map.contains_key(&Key(14)));
}
fn main() {
    let mut a = HashMap::with_hasher(Loud("a", 3));
    fill(&mut a, 12);
    looks(&mut a);
    for (k, v) in &a { print!(" {}={v}", k.0) }
    println!();
    println!("{:?} {:?}", a.keys().map(|k| k.0).collect::<Vec<_>>(), a.values().rev_sum());
    let mut b = a.clone();
    println!(" cloned");
    b.retain(|k, v| { *v += 1; k.0 % 2 == 0 });
    println!(" {:?}", b.iter().map(|(k, v)| (k.0, *v)).collect::<Vec<_>>());
    fill(&mut b, 40);
    println!(" {:?}", b.extract_if(|k, _| k.0 % 3 == 0).map(|(k, v)| k.0 + v).collect::<Vec<_>>());
    b.shrink_to_fit();
    println!(" {:?}", b.iter_mut().map(|(k, v)| { *v += 1; k.0 }).collect::<Vec<_>>());
    b.clone_from(&a);
    println!(" {}", b.len());
    a.clear();
    fill(&mut a, 3);
    println!(" {:?}", a.drain().map(|(k, v)| (k.0, v)).collect::<Vec<_>>());
    drop(a);
    println!("a is gone");
    for (k, v) in b { print!(" {}:{v}", k.0) }
    println!("b is gone");
    let s: HashSet<Key, Loud> = (0..6).map(Key).collect();
    let t: HashSet<Key, Loud> = (3..9).map(Key).collect();
    println!(" {:?}", s.union(&t).map(|k| k.0).collect::<Vec<_>>());
    println!(" {:?}", s.intersection(&t).map(|k| k.0).collect::<Vec<_>>());
    println!(" {:?}", s.difference(&t).map(|k| k.0).collect::<Vec<_>>());
    println!(" {}", s == t);
    // One that says nothing of its hasher.
    let mut u = HashMap::new();
    for i in 0..500u32 { *u.entry(i * i % 97).or_insert(i) += 1 }
    println!(" {} {:?} {:?}", u.len(), u.get(&4), u.contains_key(&5)); println!(" {:?}", u.remove(&9));
    if let Entry::Occupied(e) = u.entry(16) { println!(" {:?}", e.remove_entry()) }
    println!(" {} {}", u.values().sum::<u32>(), u.clone() == u);
    println!("end");
}
trait RevSum { fn rev_sum(self) -> u32; }
impl<'a, I: Iterator<Item = &'a u32>> RevSum for I { fn rev_sum(self) -> u32 { self.fold(0, |a, b| a * 3 % 1000 + b) } }
