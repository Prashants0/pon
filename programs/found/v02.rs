// rustc --edition 2024: true. In Tovi the final insert scans 46 slots
// in seek, then 46 again in put (collections.tovi:878-887,829).
use std::collections::HashSet;
fn main() {
    let mut s = HashSet::with_capacity(1_000_000);
    for i in 1..995901u32 { s.insert(i); }
    println!("{}", s.insert(995901));
}
