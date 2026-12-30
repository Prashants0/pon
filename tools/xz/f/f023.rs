use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let b:Box<dyn Fn(i32)->i32+Sync>=Box::new(|x|x+1); thread::scope(|s|{ let h=s.spawn(||b(1)); println!("{}",h.join().unwrap()+b(5)); }); }
