// medium: other result | crates/tovi_front/src/types.rs needs_drop
// Rest of xs26, which was repaired for the three locks only: array::IntoIter has an `impl Drop` in Rust for every T, env::Args holds a Vec. Repair: a list of the library types that always need it, compared by a test with rustc.
// rustc: true true
// Tovi 135b11480: false false
use std::mem::needs_drop;
fn main() { println!("{} {}", needs_drop::<std::array::IntoIter<u8, 2>>(), needs_drop::<std::env::Args>()); }
