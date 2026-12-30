use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
static C:Mutex<Rc<i32>>=Mutex::new(todo!()); fn main(){}
