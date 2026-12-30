mod a { use std::f64; use std::char; use std::i32; pub fn f() { println!("{} {} {:?} {} {}", f64::MAX, f64::sqrt(4.0), char::from_digit(3, 10), char::MIN as u32, i32::BITS); } }
fn main() { a::f(); { use std::f64; println!("{} {}", f64::MAX, f64::sqrt(9.0)); } }
