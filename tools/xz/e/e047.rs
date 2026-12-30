use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static R: RwLock<Cell<i32>> = RwLock::new(Cell::new(1)); fn main(){ println!("{}",R.read().unwrap().get()); }
