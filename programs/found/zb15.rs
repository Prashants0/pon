fn main(){let _=vec![1].insert_mut(2,3);}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Wrong panic location. Both exit 101 with the same insertion error.
// Rust reports the call at 1:25, Tovi reports library/tovi:1:0.
// lower.rs:2428: propagate caller location through Vec::insert_mut like Vec::insert.
