use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let b:Box<dyn Fn()->i32+RefUnwindSafe>=Box::new(||1); let r=catch_unwind(||b()); println!("{}",r.is_err()); }
