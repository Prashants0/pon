use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn main(){ let f:fn(u8)->! =panic_any; println!("{:?}",catch_unwind(||{ f(4); }).unwrap_err().downcast::<u8>()); }
