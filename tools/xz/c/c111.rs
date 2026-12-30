use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ println!("{:?} {:?}",thread::current().id(),thread::spawn(||thread::current().id()).join().unwrap()); println!("{:?}",thread::current()); }
