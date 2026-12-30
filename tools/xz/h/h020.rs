use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let m=Mutex::new(vec![1]); thread::scope(|s|{ let g=m.lock().unwrap(); s.spawn(||println!("{}",g.len())).join().unwrap(); }); }
