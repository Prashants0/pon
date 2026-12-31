// rustc 1.100.1 refuses this (error[E0505]: cannot move out of `v` because it is borrowed).
// Tovi accepted it: what follows from two traits one after the other was taken for something that borrows nothing,
// so its owner could go away while it was still used.
trait Tr { type N; fn go(self) -> Self::N; }
impl<'a> Tr for &'a Vec<i32> { type N = std::slice::Iter<'a, i32>; fn go(self) -> Self::N { self.iter() } }
trait U { type M; fn up(self) -> Self::M; }
impl<'a> U for std::slice::Iter<'a, i32> { type M = &'a [i32]; fn up(self) -> Self::M { self.as_slice() } }
fn f<C: Default>(mut v: C) where for<'a> &'a C: Tr, for<'a> <&'a C as Tr>::N: U { let i = (&v).go().up(); drop(v); drop(i); }
fn main() { f::<Vec<i32>>(Default::default()); println!("k"); }
