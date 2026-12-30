use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn f(b:Box<dyn Fn()+Send>){ thread::spawn(move||b()).join().unwrap(); } fn main(){ f(Box::new(||println!("x"))); }
