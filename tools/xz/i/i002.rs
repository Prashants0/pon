use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let m=Mutex::new(vec![1]); let g=m.lock().unwrap(); let v=m.into_inner().unwrap(); println!("{} {}",g.len(),v.len()); }
