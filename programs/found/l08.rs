// d: fields through a hand-written Deref/DerefMut: "`Guard` has no field `n`" (says nothing of Deref); `(*g).n`: "dereferencing with a custom `Deref` is not supported". Near to h30.
// rustc 1.100.1: prints `2`
use std::ops::{Deref, DerefMut};
struct Node { n: u32 }
struct Guard<'a>(&'a mut Node);
impl Deref for Guard<'_> { type Target = Node; fn deref(&self) -> &Node { self.0 } }
impl DerefMut for Guard<'_> { fn deref_mut(&mut self) -> &mut Node { self.0 } }
fn main() { let mut node = Node { n: 1 }; let mut g = Guard(&mut node); g.n += 1; println!("{}", g.n); }
