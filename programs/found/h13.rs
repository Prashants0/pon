// a: unwrap_or_default gives a null Box.
// rustc 1.100.1: prints `0`
// Tovi: exit -11:
// Place: as h12.
fn main() { let b: Box<i32> = None.unwrap_or_default(); println!("{b}"); }
