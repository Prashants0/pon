use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f<'a>(m:&Mutex<&'a str>, s:&'a str){ *m.lock().unwrap()=s; } fn main(){ let m=Mutex::new("a"); { let s=String::from("b"); f(&m,&s); } println!("{}",m.lock().unwrap()); }
