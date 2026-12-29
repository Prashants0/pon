// Both debug and release: rustc and base accept, Pon reports ambiguous for a block importing a function and a trait by glob.
mod a{pub trait T{fn f(&self){}}impl T for i32{}}mod b{pub fn T(){}}fn main(){use a::*;use b::*;1i32.f()}
