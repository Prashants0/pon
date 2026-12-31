fn main(){let _=char::decode_utf16([65u16]);}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Needless refusal: Rust succeeds, Tovi unsupported on char. The fully qualified
// std::char::decode_utf16 works. Resolve char::decode_utf16 through std::char
// in the prelude as well as looking up primitive associated functions (names.rs,
// check/call.rs).
