use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let mut m=Mutex::new(1); let a=m.get_mut().unwrap(); let b=m.lock().unwrap(); *a+=*b; }
