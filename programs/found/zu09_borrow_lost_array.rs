// rustc 1.100.1 refuses this (error[E0505]: cannot move out of `v` because it is borrowed).
// Tovi accepted it: what follows from an array of `&'a C` was taken for something that borrows nothing,
// so its owner could go away while it was still used.
trait Tr { type N; fn go(self) -> Self::N; }
impl<'a> Tr for [&'a Vec<i32>; 2] { type N = std::slice::Iter<'a, i32>; fn go(self) -> Self::N { self[0].iter() } }
fn f<C: Default>(mut v: C) where for<'a> [&'a C; 2]: Tr { let i = [&v, &v].go(); drop(v); drop(i); }
fn main() { f::<Vec<i32>>(Default::default()); println!("k"); }
