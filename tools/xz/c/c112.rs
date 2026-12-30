use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let m=Mutex::new(5); let s=format!("{:>4}|{:?}",m.lock().unwrap(),RwLock::new("a").read().unwrap()); println!("{s}"); }
