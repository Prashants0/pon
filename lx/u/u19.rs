use std::convert::Infallible;
enum T { A(i32), B(((((((((Infallible, u8), u8), u8), u8), u8), u8), u8), u8)) } fn f(t: T) -> i32 { let T::A(n) = t; n } fn main() { println!("{}", f(T::A(3))); }
