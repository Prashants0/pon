use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let v=vec![1,2]; let r=thread::scope(|s| s.spawn(||&v[1]).join().unwrap()); println!("{r}"); }
