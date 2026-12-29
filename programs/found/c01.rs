use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(PartialEq, Eq)]
struct K(i32);
impl PartialOrd for K { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for K {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self.0, o.0) {
            (0, 1) | (1, 2) | (2, 0) => Ordering::Less,
            (1, 0) | (2, 1) | (0, 2) => Ordering::Greater,
            _ => Ordering::Equal,
        }
    }
}

fn main() {
    let mut m = BTreeMap::new();
    for i in 0..3 { m.insert(K(i), i); }
    let _ = m.range(K(0)..=K(1)).count();
    println!("ok");
}
