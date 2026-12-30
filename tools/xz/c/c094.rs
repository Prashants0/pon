use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let m=Mutex::new(String::from("a")); let l=m.lock().unwrap().len(); println!("{l} {}",m.lock().unwrap().to_uppercase()); let x=&mut *m.lock().unwrap(); x.push('b'); println!("{x}"); }
