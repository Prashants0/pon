use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let (t,r)=channel::<i32>(); thread::scope(|s|{ s.spawn(move||{for x in &r {println!("{x}")}}); t.send(1).unwrap(); drop(t); }); }
