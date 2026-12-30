use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn mk(n:i32)->D{ if n==3 { panic!("three") } D(n) } fn main(){ let r=catch_unwind(||{ let a=[mk(1),mk(2),mk(3),mk(4)]; a.len() }); println!("{}",r.is_err()); let r=catch_unwind(||{ let t=(mk(5),Box::new(mk(6)),vec![mk(7),mk(3)]); t.0.0 }); println!("{}",r.is_err()); }
