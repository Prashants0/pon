use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut g=vec![]; for i in 0..2 { let x=Mutex::new(i); g.push(x.lock().unwrap()) } }
