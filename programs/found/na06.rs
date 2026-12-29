// False syntax error, valid rustc (no error number), assert_ne! expression fragment accepts continue as u16 where ordinary Rust outside the macro does not. Hunt 52465192449 fuzz.
fn main() { for _ in 0..1 { assert_ne!(1u16, (continue as u16)); } }
