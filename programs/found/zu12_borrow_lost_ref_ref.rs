// rustc 1.100.1 refuses this (error[E0597]: `r` does not live long enough).
// Tovi accepted it: what follows from a reference to a reference was taken for something that borrows nothing,
// so its owner could go away while it was still used.
trait Tr { type N; fn go(self) -> Self::N; }
impl<'a, 'b> Tr for &'a &'b Vec<i32> { type N = &'a &'b Vec<i32>; fn go(self) -> Self::N { self } }
fn f<C: Default>(mut v: C) where for<'a, 'b> &'a &'b C: Tr { let i = { let r = &v; let o = (&r).go(); o }; drop(v); drop(i); }
fn main() { f::<Vec<i32>>(Default::default()); println!("k"); }
