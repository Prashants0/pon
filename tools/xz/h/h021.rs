use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let m=Mutex::new(vec![1]); thread::scope(|s|{ let g=m.lock().unwrap(); let r=&*g; s.spawn(move||println!("{}",r.len())).join().unwrap(); }); }
