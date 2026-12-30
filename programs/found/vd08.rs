use std::cell::Cell;
fn main() { let c = Cell::new(5); let p = c.as_ptr(); unsafe { *p += 1; println!("{}", *p); } println!("{}", c.get()); let mut d = Cell::new(1); *d.get_mut() += 1; println!("{:?}", d); }
