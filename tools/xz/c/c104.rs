use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ thread::spawn(||{ panic!("t") }); thread::sleep(Duration::from_millis(100)); println!("end"); panic!("m"); }
