// rustc 1.100.1 refuses this (error[E0505]: cannot move out of `v` because it is borrowed).
// Tovi accepted it: what follows from an `Option<&'a C>` was taken for something that borrows nothing,
// so its owner could go away while it was still used.
trait Tr { type N; fn go(self) -> Self::N; }
impl<'a> Tr for Option<&'a Vec<i32>> { type N = std::slice::Iter<'a, i32>; fn go(self) -> Self::N { self.unwrap().iter() } }
fn f<C: Default>(mut v: C) where for<'a> Option<&'a C>: Tr { let i = Some(&v).go(); drop(v); drop(i); }
fn main() { f::<Vec<i32>>(Default::default()); println!("k"); }
