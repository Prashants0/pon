fn main(){let _='é'.encode_utf16(&mut []);}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Wrong panic message. Rust prints U+00E9, Tovi U+E9. Both exit 101.
// Rust points inside core/char/methods.rs, Tovi to library/tovi:1:0.
// std.tovi:4357: pad uppercase hexadecimal code points to at least four digits.
