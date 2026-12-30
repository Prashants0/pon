use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ static M:RwLock<i32>=RwLock::new(1); let g:&'static RwLockReadGuard<i32>=Box::leak(Box::new(M.read().unwrap())); thread::spawn(move||{println!("{}",**g);}).join().unwrap(); }
