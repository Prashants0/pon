// Both debug and release: rustc rejects private associated constant N (E0624), Tovi accepts in an array length.
mod a{pub struct S;impl S{const N:usize=2;}} struct T([i32;a::S::N]); fn main(){}
