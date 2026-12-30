use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn f(v:&mut Vec<D>){ let x=v.pop().unwrap(); v.push(D(10)); if x.0==2 { panic!("p") } v.push(x); } fn main(){ let mut v=vec![D(1),D(2)]; let r=catch_unwind(AssertUnwindSafe(||f(&mut v))); println!("{} {}",r.is_err(),v.len()); }
