use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let mut x=5; let p=&mut x as *mut i32; thread::spawn(move||{let q=p; q.is_null();}); }
