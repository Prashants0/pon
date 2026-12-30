use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let (t,r)=channel::<i32>(); for x in r { println!("{x}"); } drop(t); println!("{:?}",r.try_recv()); }
