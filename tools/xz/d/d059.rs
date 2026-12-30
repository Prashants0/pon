use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
thread_local!{ static N: Cell<i32> = Cell::new(1); } fn main(){ N.set(5); thread::spawn(||{ N.with(|n| n.set(n.get()+1)); println!("{}",N.get()); }).join().unwrap(); println!("{}",N.get()); }
