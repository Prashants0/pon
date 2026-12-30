use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let m=Mutex::new(None); { let t=String::from("b"); *m.lock().unwrap()=Some(&t); } println!("{:?}",m.lock()); }
