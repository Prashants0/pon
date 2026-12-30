use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn g<T:UnwindSafe>(_:T){} fn main(){ g(Rc::new(1)); g(vec![Cell::new(1)]); g(Arc::new(Mutex::new(Cell::new(1)))); println!("ok"); }
