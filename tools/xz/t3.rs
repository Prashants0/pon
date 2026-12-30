// xz11 (heavy, crash of a valid common program, all modes, ARM64 and x86-64): `retain` on an EMPTY BTreeMap or BTreeSet ends
// with SIGSEGV (139) when the program has threads or catch_unwind, or when the key or value has a drop of its own.
// rustc: 0 / 0 / 1. Pon 2ea2a9dc4 to 972a2eeda: SIGSEGV. The join line without threads (pon83) is right.
// Also after clear(), pop_first() of the last entry, split_off that took all, mem::take.
// Place: crates/pon_front/src/collections.pon, BTreeMap::retain, the part under `if unwinds() || loud::<(K, V)>()`:
// `Drop for Keep` calls free_nodes::<K, V>(self.from.map.root) with root 0. Repair: return early if self.root == 0
// (as append does), or let free_nodes accept 0.
// Else right: 3024 cases (append, split_off, retain, clear, insert, remove, take, into_iter, entry, extend, sizes 0 to 30, a
// drop that panics at each place) are the same as with rustc in debug and --release.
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
