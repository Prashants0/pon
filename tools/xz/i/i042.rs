use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static P:Mutex<Option<Box<i32>>>=Mutex::new(None); fn main(){ *P.lock().unwrap()=Some(Box::new(4)); println!("{:?}",P.lock().unwrap()); }
