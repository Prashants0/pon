// A `let` keeps the temporary value behind `&*` and `&mut *`.
use std::cell::RefCell;
use std::collections::BinaryHeap;
use std::rc::Rc;
fn main() {
    let c = RefCell::new(4);
    {
        let r = &*c.borrow();
        print!("{r} ");
    }
    {
        let r = &mut *c.borrow_mut();
        *r += 1;
        print!("{r} ");
    }
    let mut h = BinaryHeap::from([5, 1]);
    {
        let r = &mut *h.peek_mut().unwrap();
        *r += 1;
        print!("{r} ");
    }
    let s = &*String::from("a");
    let n = &*Rc::new(4);
    println!("{s} {n}");
}
