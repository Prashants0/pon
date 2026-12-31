// Both debug and release: rustc accepts, Tovi reports unknown-method with a module-level function named T.
mod a{pub trait T{fn f(&self){}} impl T for i32{}} use a::*;fn T(){} fn main(){1i32.f()}
