use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f<'a>(m:&'a Mutex<Vec<i32>>)->&'a i32{ &m.lock().unwrap()[0] } fn main(){ f(&Mutex::new(vec![1])); }
