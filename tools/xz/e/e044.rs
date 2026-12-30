use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let (t,r)=channel::<i32>(); drop(t); thread::scope(|s|{ s.spawn(move||println!("{}",r.recv().is_err())); }); }
