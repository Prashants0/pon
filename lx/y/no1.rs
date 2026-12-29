use std::convert::Infallible; fn f<const N: usize>(r: [Infallible; N]) -> i32 { match r { } } fn main() { println!("{}", f([])); }
