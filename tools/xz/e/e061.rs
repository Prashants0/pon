use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let (t,r)=sync_channel(3); { let s=String::from("b"); t.send(&s).unwrap(); } println!("{}",r.recv().unwrap()); }
