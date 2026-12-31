// f9d9cf0f3. rustc 1.100.1 prints 0. Tovi panics "Hash table capacity overflow".
// collections.tovi HashMap::shrink_to calls buckets_for before checking that
// the requested minimum is already at or above capacity. Return early instead.
// HashSet has the same problem, including with a nonempty table.
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, DefaultHasher};
fn main() {
    let mut m: HashMap<u8, u8, BuildHasherDefault<DefaultHasher>> = HashMap::default();
    m.shrink_to(usize::MAX);
    println!("{}", m.len());
}
