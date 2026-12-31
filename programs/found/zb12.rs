struct No;
fn main(){
let _=std::char::MIN;
}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Serious wrong accept. Rust E0425, Tovi builds and exits 0.
// char::MIN exists, but the module std::char does not export MIN.
// consts.rs:166 and path resolution: check module exports before falling
// back to primitive associated constants. Keep char::MIN available.
