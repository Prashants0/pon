use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ static M:RwLock<i32>=RwLock::new(1); let g=M.read().unwrap(); thread::spawn(move||{drop(g);}); }
