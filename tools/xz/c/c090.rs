use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*;
fn main(){ let c=OnceLock::new(); let r=catch_unwind(||{c.set(1).unwrap();}); println!("{} {:?}",r.is_ok(),c); }
