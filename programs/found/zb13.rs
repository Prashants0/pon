#[derive(Copy)] struct C(u8);impl Clone for C{fn clone(&self)->Self{println!("clone");*self}}fn main(){let _=[C(1)].repeat(3);}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Wrong output. Rust prints clone once. Tovi prints clone three times.
// std.tovi:3401 calls extend_from_slice for every repetition. Match Rust by
// cloning the first slice once, then copying already initialized Copy elements
// for the remaining repetitions. Preserve zero repetitions without cloning.
