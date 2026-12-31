// Both debug and release: rustc rejects ambiguous M (E0659), Tovi accepts.
mod a{pub struct M;} mod b{pub mod M{pub fn f(){}}} use a::*; use b::*; fn main(){M::f()}
