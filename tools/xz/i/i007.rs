use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f(m:&Mutex<Vec<i32>>)->MutexGuard<Vec<i32>>{ m.lock().unwrap() } fn main(){ let m=Mutex::new(vec![1]); println!("{}",f(&m).len()); }
