use std::cell::{Cell, RefCell};
fn main() { let c = Cell::new(1); let r = RefCell::new(vec![1]); let a = format_args!("{:?} {:?}", c, r); c.set(2); r.borrow_mut().push(5); println!("{}", a); println!("{}", a); }
