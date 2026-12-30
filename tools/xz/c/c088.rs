use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let (s,_r)=channel::<i32>(); let r=catch_unwind(||{s.send(1).unwrap();}); println!("{}",r.is_ok()); }
