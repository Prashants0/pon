use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let l=RwLock::new(""); { let s=String::from("b"); *l.write().unwrap()=&s; } println!("{}",l.read().unwrap()); }
