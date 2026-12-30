use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn main(){ let e=catch_unwind(||{ let _a=D(1); panic_any(D(2)); }).unwrap_err(); println!("got"); drop(e); println!("end"); }
