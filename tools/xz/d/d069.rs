use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
thread_local!{ static A: D = D(1); } fn main(){ let r=thread::spawn(||{ let _x=D(5); A.with(|_| panic!("in with")) }).join(); println!("{}",r.is_err()); }
