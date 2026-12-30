use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let c=Rc::new(RefCell::new(0)); let _=catch_unwind(||{ *c.borrow_mut()+=1; }); println!("{c:?}"); }
