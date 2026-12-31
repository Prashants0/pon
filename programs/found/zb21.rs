fn main(){let f= <[u8]>::as_chunks::<1>;println!("{:?}",f(&[1]));}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Needless refusal. Rust prints ([[1]], []), Tovi unknown-type even with
// the explicit const argument. Same for array_windows::<1>. Check function
// value instantiation in check/call.rs for slice methods with const parameters.
// Bind the element from the receiver type and the number from the turbofish.
