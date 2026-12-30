// `retain` on maps and sets without entries, in a program that cleans up after panics.
use std::collections::{BTreeMap, BTreeSet};
fn main() {
    let mut m: BTreeMap<i32, String> = BTreeMap::new();
    m.retain(|_, v| v.len() > 1);
    println!("{}", m.len());
    let mut s: BTreeSet<i32> = BTreeSet::new();
    s.retain(|x| *x > 1);
    println!("{}", s.len());
    println!("{}", std::thread::spawn(|| 1).join().unwrap());
}
