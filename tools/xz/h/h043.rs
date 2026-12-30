use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let (t,r)=channel::<Rc<Cell<i32>>>(); let e=catch_unwind(||{ t.send(Rc::new(Cell::new(1))).unwrap(); }); println!("{} {}",e.is_ok(),r.recv().unwrap().get()); }
