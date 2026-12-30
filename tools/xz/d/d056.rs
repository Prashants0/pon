use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn g<T:RefUnwindSafe>(_:&T){} fn main(){ g(&AtomicI32::new(1)); g(&OnceLock::from(1)); g(&vec![1]); println!("ok"); }
