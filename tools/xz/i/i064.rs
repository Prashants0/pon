use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let m=Mutex::new(String::new()); let n={ let mut g=m.lock().unwrap(); g.push('a'); g.len() }; println!("{n} {}",m.into_inner().unwrap()); }
