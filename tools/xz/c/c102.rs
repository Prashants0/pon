use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let r=thread::spawn(||->i32{ std::process::exit(4) }).join(); println!("{r:?}"); }
