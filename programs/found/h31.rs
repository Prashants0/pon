// d: "there is no type `std::mem`" / `std::cell::Cell`, though Rust has them (with `use` the message is right).
// rustc 1.100.1: prints `4`
// Tovi: exit 1: error[unknown-type]: there is no type `std::mem`
// Place: check/call.rs `path_call` -> `qualified`.
fn main() { println!("{}", std::mem::size_of::<u32>()); }
