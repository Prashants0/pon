use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let c=Mutex::new(1); let r=catch_unwind(||{ let _g=c.lock().unwrap(); panic!() }); println!("{} {}",r.is_err(),c.is_poisoned()); }
