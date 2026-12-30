use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ thread::spawn(||loop{ thread::sleep(Duration::from_secs(1)); }); println!("end"); }
