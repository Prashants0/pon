use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

fn main() {
    let m: BTreeMap<i32, i32> = BTreeMap::new();
    let s: BTreeSet<i32> = BTreeSet::new();
    println!("{} {}", m.range(5..3).count(), s.range((Bound::Excluded(5), Bound::Excluded(5))).count());
}
