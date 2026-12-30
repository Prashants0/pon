use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let (s,r)=sync_channel::<i32>(1); let s:&'static SyncSender<i32>=Box::leak(Box::new(s)); thread::spawn(move||{s.send(1).unwrap();}).join().unwrap(); println!("{:?}",r.recv()); }
