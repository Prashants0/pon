// rustc --edition 2024: 2. Both entries survive in Tovi too.
// collections.tovi:86-93 feeds the same word to mixed for both lengths.
// For the 7-byte string it uses "key1" + "1006" then XORs byte 7 with 7.
// For 8 bytes it uses "key11009" then XORs byte 7 with 8.
use std::collections::HashSet;
fn main() {
    assert_eq!(b'6' ^ 7, b'9' ^ 8);
    println!("{}", HashSet::from(["key1006", "key11009"]).len());
}
