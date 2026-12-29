// Wrong accept: rustc codegen rejects array too large for target, unnumbered, metadata succeeds. Fuzz edits 52467170238.
fn main() { let z = [1u64; !30]; println!("{}", z[3]); }
