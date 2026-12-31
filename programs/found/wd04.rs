// WRONG ACCEPT (low, old; neighbour of `use ::name` in b48b74e4).
// rustc: E0433, `alloc` is no imported crate without `extern crate alloc;`. Tovi: accepted, prints 1.
// The same without the first `::`, and `alloc::vec::Vec::<u8>::new()` in an expression.
// Place: names.rs 171 and 206, modules.rs 119.
use ::alloc::rc::Rc;
fn main() { println!("{}", Rc::new(1)); }
