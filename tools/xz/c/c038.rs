use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn f(b:Arc<dyn Fn()+Send+Sync>){ thread::spawn(move||b()).join().unwrap(); } fn main(){ f(Arc::new(||println!("x"))); }
