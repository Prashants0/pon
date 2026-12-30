use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn main(){ let m=Arc::new(Mutex::new(D(1))); let k=m.clone(); let r=thread::spawn(move||{ let a=D(2); let mut g=k.lock().unwrap(); g.0=4; let b=D(3); let _z=(a,b); if g.0>1 { panic!() } }).join(); println!("{}",r.is_err()); println!("{}",match m.lock() { Ok(_)=>0, Err(e)=>e.into_inner().0 }); }
