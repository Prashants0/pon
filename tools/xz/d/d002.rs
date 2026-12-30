use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let mut v=vec![1]; thread::scope(|s|{ let h=s.spawn(||v.push(1)); h.join().unwrap(); println!("{}",v.len()); }); }
