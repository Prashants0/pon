// f9d9cf0f3. Known issue. rustc 1.100.1 prints 2. Tovi prints 1.
// collections.tovi HashTable::room and HashIndex::resize reuse stored hashes.
// During growth recompute each moved key's hash with the supplied BuildHasher.
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicUsize, Ordering};
static N: AtomicUsize = AtomicUsize::new(0);
#[derive(Default)]
struct H;
impl Hasher for H {
    fn write(&mut self, _: &[u8]) {}
    fn finish(&self) -> u64 { N.fetch_add(1, Ordering::Relaxed); 0 }
}
fn main() {
    let mut m: HashMap<i32, (), BuildHasherDefault<H>> = HashMap::default();
    m.insert(1, ());
    m.reserve(32);
    println!("{}", N.load(Ordering::Relaxed));
}
