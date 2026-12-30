use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let (s,r)=channel(); { let t=String::from("b"); s.send(&t).unwrap(); } println!("{:?}",r.recv()); }
