use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn main(){ let (t,r)=channel::<D>(); t.send(D(1)).unwrap(); t.send(D(2)).unwrap(); drop(r); println!("dropped"); let e=t.send(D(3)); println!("{:?}",e.is_err()); drop(e); println!("end"); }
