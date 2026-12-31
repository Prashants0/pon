// WRONG LOCATION, pre-existing. rustc --edition 2024 -O points to
// borrow_mut in main. Tovi f6080dc points to 3:9, tovi31 to 2:9,
// within the library, but names this file. All panic "RefCell already borrowed" (101).
use std::cell::{Cell, RefCell};
use std::rc::Rc;
struct D(i32);
impl Drop for D {fn drop(&mut self){print!("{} ",self.0);}}

fn main(){let x=RefCell::new(1);let _g=x.borrow();let _h=x.borrow_mut();println!("end");}
