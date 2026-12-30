use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let (s,r)=channel::<i32>(); let r=Arc::new(r); drop(s); thread::spawn(move||{let _=r.recv();}); }
