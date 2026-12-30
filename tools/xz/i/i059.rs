use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct A(RefCell<i32>); fn main(){ let a=Arc::new(A(RefCell::new(1))); thread::spawn(move||a.0.replace(2)).join().unwrap(); }
