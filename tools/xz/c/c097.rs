use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
struct S(*mut u8); unsafe impl Send for S {} fn main(){ let s=S(std::ptr::null_mut()); thread::spawn(move||{let s=s; println!("{}",s.0.is_null());}).join().unwrap(); }
