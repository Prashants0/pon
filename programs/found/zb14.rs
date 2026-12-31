fn main(){let a:[u8;0]=[];println!("{}",a.repeat(usize::MAX).len());}

// b571746f7 vs rustc 1.100.1, edition 2024, debug and release.
// Practical hang. Rust immediately prints 0. Both Tovi binaries still
// running after 4 seconds. std.tovi:3401 loops usize::MAX times even though
// there are no elements. Return an empty Vec immediately for an empty slice.
