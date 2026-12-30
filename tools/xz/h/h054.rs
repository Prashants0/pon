use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let b:Box<dyn Fn()->i32+UnwindSafe+RefUnwindSafe>=Box::new(||1); println!("{}",catch_unwind(||b()).unwrap()); }
