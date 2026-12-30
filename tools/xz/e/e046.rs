use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static R: Mutex<Option<Rc<i32>>> = Mutex::new(None); fn main(){ println!("{}",R.lock().unwrap().is_none()); }
