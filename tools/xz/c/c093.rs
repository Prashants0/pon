use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let v=vec![1,2]; let n=thread::scope(|s| s.spawn(||v.len()).join().unwrap()); println!("{n}"); }
