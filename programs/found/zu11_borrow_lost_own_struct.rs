// rustc 1.100.1 refuses this (error[E0505]: cannot move out of `v` because it is borrowed).
// Tovi accepted it: what follows from a struct with a lifetime was taken for something that borrows nothing,
// so its owner could go away while it was still used.
trait Tr { type N; fn go(self) -> Self::N; }
struct R<'a, C>(&'a C);
impl<'a> Tr for R<'a, Vec<i32>> { type N = std::slice::Iter<'a, i32>; fn go(self) -> Self::N { self.0.iter() } }
fn f<C: Default>(mut v: C) where for<'a> R<'a, C>: Tr { let i = R(&v).go(); drop(v); drop(i); }
fn main() { f::<Vec<i32>>(Default::default()); println!("k"); }
