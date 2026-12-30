use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
static C:LazyLock<Mutex<Cell<i32>>>=LazyLock::new(||Mutex::new(Cell::new(1))); fn main(){ C.lock().unwrap().set(4); println!("{:?}",C.lock().unwrap().get()); }
