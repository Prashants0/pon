struct N(u8);fn main(){let mut x=[1,2];let y=x.chunk_by_mut(|a,b|a==b);println!("{:?}",y);}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Needless refusal. Rust prints ChunkByMut even for a closure predicate.
// Tovi reports not-printable. std.tovi:3159: implement Debug for ChunkByMut
// without requiring the predicate closure to implement Debug.
