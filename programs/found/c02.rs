use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
struct K(i32, &'static str);
impl PartialEq for K { fn eq(&self, o: &Self) -> bool { self.0 == o.0 } }
impl Eq for K {}
impl PartialOrd for K { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for K { fn cmp(&self, o: &Self) -> Ordering { self.0.cmp(&o.0) } }

fn main() {
    let mut a = BTreeMap::from([(K(1, "left"), 1)]);
    let mut b = BTreeMap::from([(K(1, "right"), 2)]);
    a.append(&mut b);
    let mut sa = BTreeSet::from([K(1, "left")]);
    let mut sb = BTreeSet::from([K(1, "right")]);
    sa.append(&mut sb);
    println!("{a:?} {sa:?}");
}
