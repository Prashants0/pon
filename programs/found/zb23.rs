struct N(u8);fn main(){let x=[1u8,2];println!("{:?}",x.array_windows::<1>());}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Needless refusal. Rust prints the ArrayWindows iterator, Tovi reports
// not-printable. std.tovi:3151: implement Debug with the same element
// bound and remaining-window state as Rust.
