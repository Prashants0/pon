// rustc 1.100.1 refuses this (error[E0505]: cannot move out of `v` because it is borrowed).
// Tovi accepted it: what follows from an associated type inside another one was taken for something that borrows nothing,
// so its owner could go away while it was still used.
fn f<C: Default>(mut v: C) where for<'a> &'a C: IntoIterator { let i = { let x: Option<<<&C as IntoIterator>::IntoIter as Iterator>::Item> = (&v).into_iter().next(); x }; drop(v); drop(i); }
fn main() { f::<Vec<i32>>(Default::default()); println!("k"); }
