use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let v=vec![1]; let r=&v; thread::spawn(move||{println!("{r:?}");}).join().unwrap(); }
