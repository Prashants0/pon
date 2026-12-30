use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f()->i32{ let m=Mutex::new(1); *m.lock().unwrap() } fn main(){ println!("{}",f()); }
