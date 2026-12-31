// Both debug and release: rustc and base accept, Tovi reports unknown-method with a value import named T.
mod a{pub trait T{fn f(&self){}}impl T for i32{}}mod b{pub fn T(){}}fn main(){use a::*;use b::T;1i32.f()}
