use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ static M:Mutex<i32>=Mutex::new(1); let g=M.lock().unwrap(); thread::spawn(move||{drop(g);}); }
