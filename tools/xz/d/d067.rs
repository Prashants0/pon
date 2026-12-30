use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
thread_local!{ static A: D = D(1); } fn main(){ A.with(|a| println!("a{}",a.0)); let _d=D(7); panic!("x"); }
