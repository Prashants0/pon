// rustc 1.100.1 refuses this (error[E0499]: cannot borrow `v` as mutable more than once at a time).
// Tovi accepted it: what follows from `for<'a> &'a mut C` was taken for something that borrows nothing,
// so its owner could go away while it was still used.
trait Tr { type N; fn go(self) -> Self::N; }
impl<'a> Tr for &'a mut Vec<i32> { type N = std::slice::IterMut<'a, i32>; fn go(self) -> Self::N { self.iter_mut() } }
fn f<C: Default>(mut v: C) where for<'a> &'a mut C: Tr { let i = (&mut v).go(); let r = &mut v; drop(i); let _ = r; }
fn main() { f::<Vec<i32>>(Default::default()); println!("k"); }
