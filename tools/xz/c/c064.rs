use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let m=Mutex::new(1); let r; { let g=m.lock().unwrap(); r=&*g; } println!("{r}"); }
