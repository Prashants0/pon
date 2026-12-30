use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let c=Condvar::new(); let r=catch_unwind(||{c.notify_all();}); println!("{} {:?}",r.is_ok(),c); }
