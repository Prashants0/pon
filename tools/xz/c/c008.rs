use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let c=RefCell::new(1); thread::spawn(move||{*c.borrow_mut()=2;}).join().unwrap(); }
