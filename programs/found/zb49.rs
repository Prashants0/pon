// f9d9cf0f3. rustc 1.100.1 prints None (0, Some(0)). Tovi reports Some(1).
// collections.tovi HashExtractIf::size_hint and HashSetExtractIf::size_hint
// use the live count in custom tables. Track remaining unvisited entries,
// decrementing for every visited bucket even if the predicate returns false.
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, DefaultHasher};
fn main() {
    let mut m: HashMap<u8, (), BuildHasherDefault<DefaultHasher>> = HashMap::default();
    m.insert(1, ());
    let mut it = m.extract_if(|_, _| false);
    println!("{:?} {:?}", it.next(), it.size_hint());
}
