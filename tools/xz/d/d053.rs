use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn g<T:UnwindSafe>(_:T){} fn main(){ let x=RefCell::new(1); g((1,&x)); }
