use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
fn main(){ let d=D(1); thread::scope(|s|{ let e=D(2); s.spawn(move||{ let _e=e; println!("in {}",d.0); }).join().unwrap(); println!("after"); }); println!("end"); }
