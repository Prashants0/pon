use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let m=Mutex::new([1,2,3]); for x in m.lock().unwrap().iter_mut(){*x+=1;} println!("{:?} {}",m,m.lock().unwrap()[1]); }
