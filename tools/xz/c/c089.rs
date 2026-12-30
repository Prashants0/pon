use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let (_s,r)=channel::<i32>(); let r=catch_unwind(||{let _=r.try_recv();}); println!("{}",r.is_ok()); }
