use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let a:Arc<Mutex<[i32]>>=Arc::new(Mutex::new([1,2])); println!("{}",a.lock().unwrap().len()); }
