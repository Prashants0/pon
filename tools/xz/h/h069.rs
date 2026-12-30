use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static G:Mutex<i32>=Mutex::new(1); static R:RwLock<[u8;2]>=RwLock::new([1,2]); static O:OnceLock<String>=OnceLock::new();
fn main(){ thread::spawn(||{*G.lock().unwrap()+=1; R.write().unwrap()[0]=9; O.get_or_init(||"i".into());}).join().unwrap(); println!("{} {:?} {:?}",G.lock().unwrap(),R.read().unwrap(),O.get()); }
