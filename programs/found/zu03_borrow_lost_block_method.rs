// rustc 1.100.1 refuses this (error[E0505]: cannot move out of `v` because it is borrowed).
// Tovi accepted it: what follows from a method of a generic type with its own `where &'a C: Tr` was taken for something that borrows nothing,
// so its owner could go away while it was still used.
trait Tr { type N; fn go(self) -> Self::N; }
impl<'a> Tr for &'a Vec<i32> { type N = std::slice::Iter<'a, i32>; fn go(self) -> Self::N { self.iter() } }
struct S<C>(C);
impl<C> S<C> { fn m<'a>(&'a self) -> <&'a C as Tr>::N where &'a C: Tr { (&self.0).go() } }
impl<C: Default> Default for S<C> { fn default() -> Self { S(C::default()) } }
fn f<C: Default>(w: C) where for<'a> &'a C: Tr { let mut v = S(w); let i = v.m(); drop(v); drop(i); }
fn main() { f::<Vec<i32>>(Default::default()); println!("k"); }
