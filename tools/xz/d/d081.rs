use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let o:OnceLock<i32>=OnceLock::new(); println!("{}",catch_unwind(||{ o.get_or_init(||panic!("a")); }).is_err()); println!("{:?} {} {:?} {:?}",o.get(),o.get_or_init(||4),o.set(5),o); }
