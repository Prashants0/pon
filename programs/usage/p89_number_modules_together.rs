use std::{i64, usize, u32, f64}; use std::str; use std::u64::MAX as BIG; use std::i16::*;
fn main() { println!("{} {} {}", i64::MIN, usize::MAX, u32::pow(2, 5)); println!("{:?} {}", str::from_utf8(b"ab"), str::len("abc")); println!("{BIG} {MIN} {MAX}"); println!("{}", f64::consts::E.ln()); println!("{}", str::trim(" a ")); }
