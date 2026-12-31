// `HashSet::replace` in a full set made the table larger although the value was there, and the order showed it.
use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
struct H(u64);
impl Hasher for H {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, b: &[u8]) { for x in b { self.0 = self.0 << 5 ^ *x as u64 } }
    fn write_u64(&mut self, x: u64) { self.0 ^= x }
}

fn main() {
    let mut s: HashSet<u64, BuildHasherDefault<H>> = HashSet::default();
    println!("{:?} {s:?} {}", s.replace(3), s.len());
    s.clear();
    for i in 0..7 { s.insert(i * 9); }
    println!("{s:?} {}", s.len());
    println!("{:?} {s:?} {}", s.replace(9), s.len());
    println!("{:?} {s:?} {}", s.replace(10), s.len());
    // Buckets that were full before are used again.
    for i in 0..40 {
        if i % 3 == 0 { s.remove(&(i * 9)); s.remove(&(i * 7)); }
        let old = s.replace(i * 7);
        println!("{old:?} {} {:?}", s.len(), s.iter().take(6).collect::<Vec<_>>());
    }
}
