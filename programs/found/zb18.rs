struct N;impl Clone for N{fn clone(&self)->Self{N}}fn main(){[N].clone_from_slice(&[]);}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Wrong panic text. Rust: destination and source slices have different lengths.
// Tovi: copy_from_slice: source slice length (0) does not match destination slice length (1).
// Both exit 101 at 1:66. std.tovi:3394 uses needs_drop to infer Copy.
// Use the Copy specialization criterion. N has no destructor but is not Copy.
