// Both debug and release: rustc and base accept, Tovi reports unknown-method with a local function named T.
mod a{pub trait T{fn f(&self){}} impl T for i32{}} fn main(){use a::*; fn T(){} 1i32.f()}
