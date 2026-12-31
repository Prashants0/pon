// Both debug and release: rustc and base print 1, Tovi prints 2 after a local function hides a trait.
mod a{pub trait T{fn f(self)->i32;}impl T for i32{fn f(self)->i32{1}}}
trait U{fn f(&self)->i32{2}}impl U for i32{}
fn main(){use a::*;fn T(){} println!("{}",1i32.f())}
