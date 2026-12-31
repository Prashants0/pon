// Both debug and release: rustc rejects private associated function n (E0624), Tovi accepts in an array length.
mod a{pub struct S;impl S{const fn n()->usize{2}}} struct T([i32;a::S::n()]);fn main(){}
