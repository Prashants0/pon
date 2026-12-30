use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let j=thread::spawn(||5); println!("{:?}",catch_unwind(||j.join().unwrap()).unwrap()); }
