fn go<const N:usize>(){let mut a=[1u8];let _=a.as_chunks::<N>();}
fn main(){
go::<0>();
}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Wrong panic location when the generic number becomes zero. Rust points
// to the call at 1:48; Tovi points to library/tovi:1:0. Both exit 101.
// Also verified as_chunks_mut, as_rchunks, as_rchunks_mut, array_windows.
// lower.rs:2427: include those methods in caller location propagation.
