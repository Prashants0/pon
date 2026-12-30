use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static K:RefCell<Vec<i32>> = RefCell::new(vec![1]); } fn main(){ let r=K.with(|k|k); println!("{}",r.borrow().len()); }
