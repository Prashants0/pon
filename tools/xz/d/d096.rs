use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn main(){ let mut b=Box::new((D(1),D(2))); let r=catch_unwind(AssertUnwindSafe(||{ b.0=D({ if b.1.0==2 { panic!() } 3 }); })); println!("{}",r.is_err()); println!("{} {}",b.0.0,b.1.0); }
