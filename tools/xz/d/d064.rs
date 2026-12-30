use std::sync::*; use std::sync::mpsc::*; use std::sync::atomic::*; use std::thread; use std::rc::Rc; use std::cell::*; use std::time::Duration; use std::panic::*; use std::collections::*;
struct D(i32); impl Drop for D { fn drop(&mut self) { println!("d{}", self.0) } }
thread_local!{ static A: D = D(1); static B: D = D(2); static C: D = { B.with(|b| println!("c sees {}",b.0)); D(3) }; } fn main(){ thread::spawn(||{ A.with(|_|()); C.with(|c| println!("c{}",c.0)); println!("end"); }).join().unwrap(); println!("joined"); }
