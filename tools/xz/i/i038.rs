use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
static M:Mutex<i32>=Mutex::new(1); fn main(){ M=Mutex::new(2); }
