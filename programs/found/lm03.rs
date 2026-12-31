// Both debug and release: rustc rejects E0597 (what `flat_map` goes over last is freed late, a `BTreeMap` iterator uses it then), Tovi accepted.
use std::collections::BTreeMap;
fn main() {
    let mut p;
    let s = String::from("x");
    p = vec![1].into_iter().flat_map(|_| BTreeMap::from([(1, &s), (2, &s)]));
    p.next();
}
