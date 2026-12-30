use std::cell::{Cell, RefCell};
fn main() {
    let c = Cell::new(4); let p = c.as_ptr(); unsafe { *p += 3; } println!("{}", c.get());
    let r = RefCell::new(vec![1, 2]); let q = r.as_ptr(); unsafe { (*q).push(9); println!("{}", (*q).len()); }
    println!("{:?}", r.borrow());
    let b = RefCell::new(7u8); let q = b.as_ptr(); unsafe { *q = 8; } println!("{}", b.borrow());
}
