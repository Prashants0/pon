// Both debug and release: rustc prints 1, Tovi prints 2 after a module-level function hides a trait.
mod a{pub trait T{fn f(self)->i32;} impl T for i32{fn f(self)->i32{1}}} trait U{fn f(&self)->i32{2}} impl U for i32{} use a::*; fn T(){} fn main(){println!("{}",1i32.f())}
