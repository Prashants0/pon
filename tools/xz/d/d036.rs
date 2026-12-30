use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f(x:i32)->i32{ if x==0 { 1 } else { panic_any(7u8) } } fn main(){ let r=catch_unwind(||f(1)); println!("{:?}",r.unwrap_err().downcast::<u8>().is_ok()); }
