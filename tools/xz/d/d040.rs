use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn main(){ let e=catch_unwind(||{ let x=catch_unwind(||panic_any(1i32)); let _d=D(9); resume_unwind(x.unwrap_err()); }).unwrap_err(); println!("{:?}",e.downcast_ref::<i32>()); }
