use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
fn f(x:i32)->i32{ if x==0 { panic_any(7u8) } x } fn main(){ let r=catch_unwind(||f(0)); println!("{:?}",r.unwrap_err().downcast_ref::<u8>()); }
