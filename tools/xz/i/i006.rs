use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f(m:&Mutex<Vec<i32>>)->&i32{ let g=m.lock().unwrap(); &g[0] } fn main(){ println!("{}",f(&Mutex::new(vec![1]))); }
