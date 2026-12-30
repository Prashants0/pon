use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let (s,r)=channel::<Cell<i32>>(); thread::spawn(move||{s.send(Cell::new(1)).unwrap();}).join().unwrap(); println!("{:?}",r.recv()); }
