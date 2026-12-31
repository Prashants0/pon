// Both debug and release: rustc rejects two imports named M (E0252), Tovi accepts.
mod a{pub struct M;} mod b{pub mod M{}} use a::M; use b::M; fn main(){}
