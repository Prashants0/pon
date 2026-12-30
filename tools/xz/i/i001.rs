use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut m=Mutex::new(vec![1]); let g=m.lock().unwrap(); m.get_mut().unwrap().push(2); println!("{}",g.len()); }
