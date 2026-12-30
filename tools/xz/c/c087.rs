use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let c=RwLock::new(Cell::new(1)); let r=catch_unwind(||{c.write().unwrap().set(2);}); println!("{} {:?}",r.is_ok(),c); }
