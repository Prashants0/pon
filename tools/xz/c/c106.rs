use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
struct D; impl Drop for D{fn drop(&mut self){panic!("in drop")}} fn main(){ let r=thread::spawn(||{let _d=D;}).join(); println!("{}",r.is_err()); let r=thread::spawn(||{let _v=[D];}).join(); println!("{}",r.is_err()); }
