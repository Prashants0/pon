use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let x=5; let p=&x as *const i32; thread::spawn(move||{let q=p; q.is_null();}); }
