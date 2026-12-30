use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let (s,r)=sync_channel::<Rc<i32>>(1); s.send(Rc::new(1)).unwrap(); thread::spawn(move||{drop(r);}); }
