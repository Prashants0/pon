// Both debug and release: rustc and base accept, Tovi reports ambiguous for a trait and a constant in different namespaces.
mod a{pub trait T{fn f(&self){}} impl T for i32{}} mod b{pub const T:i32=1;} use a::*;use b::*;fn main(){1i32.f()}
