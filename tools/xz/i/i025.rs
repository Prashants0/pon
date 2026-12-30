use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let (t,r)=channel(); let v=vec![1]; t.send(v).unwrap(); println!("{} {}",v.len(),r.recv().unwrap().len()); }
