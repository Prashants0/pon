use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let m=Arc::new(Mutex::new(1)); let g=m.try_lock().unwrap(); let c=m.clone(); println!("{}",thread::spawn(move||c.try_lock().is_err()).join().unwrap()); drop(g); }
