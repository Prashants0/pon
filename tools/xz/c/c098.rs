use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
struct S(Rc<u8>); fn main(){ let s=S(Rc::new(1)); thread::spawn(move||{let s=s; println!("{}",s.0);}).join().unwrap(); }
