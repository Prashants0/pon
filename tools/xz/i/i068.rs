use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let m=Mutex::new(vec![1,2]); for x in m.lock().unwrap().iter_mut() { *x+=1 } while let Some(x)=m.lock().unwrap().pop() { println!("{x}") } }
