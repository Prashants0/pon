use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let a:Arc<Mutex<dyn Fn()->i32+Send>>=Arc::new(Mutex::new(||3)); println!("{}",(a.lock().unwrap())()); }
